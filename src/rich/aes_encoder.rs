//! AES-256-GCM implementation of the crate's existing Encoder trait.

use crate::encoder::Encoder;
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use openssl::{
    error::ErrorStack,
    rand::rand_bytes,
    symm::{Cipher, decrypt_aead, encrypt_aead},
};
use thiserror::Error;
use zeroize::Zeroizing;

use std::cell::Cell;

const FORMAT: &[u8; 4] = b"AES\x01";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const HEADER_LEN: usize = FORMAT.len() + NONCE_LEN;
const PASSWORD_SETTINGS_VERSION: u8 = 1;
const SALT_LEN: usize = 16;
/// The password settings store one version byte followed by the salt.
pub const PASSWORD_SETTINGS_LEN: usize = 1 + SALT_LEN;

/// Encrypts with a shared AES-256 key and a fresh random nonce per message.
/// Use a key for at most 2^32 encryptions across all instances sharing that key.
pub struct AESEncoder {
    key: Zeroizing<[u8; KEY_LEN]>,
    ok: Cell<bool>,
}

#[derive(Debug, Error)]
pub enum AESEncoderError {
    #[error("OpenSSL operation failed")]
    OpenSsl(#[from] ErrorStack),
    #[error("invalid Base64 key")]
    Base64(#[from] base64::DecodeError),
    #[error("an AES-256 key must be exactly 32 bytes")]
    KeyLength,
    #[error("invalid or unsupported password settings")]
    PasswordSettings,
    #[error("Argon2id key derivation failed")]
    KeyDerivation(#[from] argon2::Error),
    #[error("message is too large for one-shot encryption")]
    MessageTooLarge,
    #[error("invalid ciphertext or wrong key")]
    InvalidCiphertext,
}

impl AESEncoder {
    pub fn generate() -> Result<Self, AESEncoderError> {
        let mut key = Zeroizing::new([0; KEY_LEN]);
        rand_bytes(&mut key[..])?;
        Ok(Self {
            key: key,
            ok: Cell::new(true),
        })
    }

    /// Derives a key from a password and a fresh random salt.
    /// Save the returned settings bytes to reopen this key with `from_password`.
    pub fn generate_with_password(
        password: &str,
    ) -> Result<(Self, [u8; PASSWORD_SETTINGS_LEN]), AESEncoderError> {
        let mut settings = [0; PASSWORD_SETTINGS_LEN];
        settings[0] = PASSWORD_SETTINGS_VERSION;
        rand_bytes(&mut settings[1..])?;
        let service = Self::from_password(password, &settings)?;
        Ok((service, settings))
    }

    /// Re-derives a key from the saved settings. Decryption checks the password.
    pub fn from_password(password: &str, settings: &[u8]) -> Result<Self, AESEncoderError> {
        let settings = Self::validate_password_settings(settings)?;

        // Version 1 fixes the parameters so future changes can preserve old keys.
        let params = Params::new(64 * 1024, 3, 4, Some(KEY_LEN))?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut key = Zeroizing::new([0; KEY_LEN]);
        argon2.hash_password_into(password.as_bytes(), &settings[1..], &mut key[..])?;
        Ok(Self {
            key: key,
            ok: Cell::new(true),
        })
    }

    /// Encodes the public version and salt bytes as standard padded Base64.
    pub fn password_settings_to_base64(settings: &[u8; PASSWORD_SETTINGS_LEN]) -> String {
        STANDARD.encode(settings)
    }

    /// Decodes and validates the version and length of the saved settings.
    pub fn password_settings_from_base64(
        encoded: &str,
    ) -> Result<[u8; PASSWORD_SETTINGS_LEN], AESEncoderError> {
        let bytes = STANDARD
            .decode(encoded.trim())
            .map_err(|_| AESEncoderError::PasswordSettings)?;
        Self::validate_password_settings(&bytes)
    }

    fn validate_password_settings(
        bytes: &[u8],
    ) -> Result<[u8; PASSWORD_SETTINGS_LEN], AESEncoderError> {
        let settings: [u8; PASSWORD_SETTINGS_LEN] = bytes
            .try_into()
            .map_err(|_| AESEncoderError::PasswordSettings)?;
        if settings[0] != PASSWORD_SETTINGS_VERSION {
            return Err(AESEncoderError::PasswordSettings);
        }
        Ok(settings)
    }

    /// Imports a raw AES-256 key. The caller still owns the source bytes.
    pub fn from_key(bytes: &[u8]) -> Result<Self, AESEncoderError> {
        let mut key = Zeroizing::new([0; KEY_LEN]);
        if bytes.len() != key.len() {
            return Err(AESEncoderError::KeyLength);
        }
        key.copy_from_slice(bytes);
        Ok(Self {
            key: key,
            ok: Cell::new(true),
        })
    }

    pub fn from_base64(encoded: &str) -> Result<Self, AESEncoderError> {
        let bytes = Zeroizing::new(STANDARD.decode(encoded.trim())?);
        Self::from_key(&bytes)
    }

    /// Exports the unencrypted secret key as Base64 text.
    pub fn to_base64(&self) -> String {
        STANDARD.encode(&self.key[..])
    }

    pub fn try_encode(&self, data: &mut Vec<u8>) -> Result<(), AESEncoderError> {
        let cipher = Cipher::aes_256_gcm();
        if data.len() > i32::MAX as usize - cipher.block_size() {
            return Err(AESEncoderError::MessageTooLarge);
        }

        // Layout: format | 12-byte nonce | ciphertext | 16-byte tag.
        let mut envelope = Vec::with_capacity(HEADER_LEN + data.len() + TAG_LEN);
        envelope.extend_from_slice(FORMAT);
        envelope.resize(HEADER_LEN, 0);
        rand_bytes(&mut envelope[FORMAT.len()..])?;

        let mut tag = [0; TAG_LEN];
        let ciphertext = encrypt_aead(
            cipher,
            &self.key[..],
            Some(&envelope[FORMAT.len()..HEADER_LEN]),
            &envelope,
            data,
            &mut tag,
        )?;
        envelope.extend_from_slice(&ciphertext);
        envelope.extend_from_slice(&tag);
        *data = envelope;
        Ok(())
    }

    pub fn try_decode(&self, data: &mut Vec<u8>) -> Result<(), AESEncoderError> {
        if data.len() < HEADER_LEN + TAG_LEN || !data.starts_with(FORMAT) {
            return Err(AESEncoderError::InvalidCiphertext);
        }

        let cipher = Cipher::aes_256_gcm();
        let tag_start = data.len() - TAG_LEN;
        let ciphertext = &data[HEADER_LEN..tag_start];
        if ciphertext.len() > i32::MAX as usize - cipher.block_size() {
            return Err(AESEncoderError::InvalidCiphertext);
        }

        let plaintext = decrypt_aead(
            cipher,
            &self.key[..],
            Some(&data[FORMAT.len()..HEADER_LEN]),
            &data[..HEADER_LEN],
            ciphertext,
            &data[tag_start..],
        )
        .map_err(|_| AESEncoderError::InvalidCiphertext)?;
        *data = plaintext;
        Ok(())
    }
}

impl Encoder for AESEncoder {
    fn encode(&self, data: &mut Vec<u8>) {
        let ok = self.try_encode(data);
        self.ok.set(ok.is_ok());
    }

    fn decode(&self, data: &mut Vec<u8>) {
        let ok = self.try_decode(data);
        self.ok.set(ok.is_ok());
    }
}
