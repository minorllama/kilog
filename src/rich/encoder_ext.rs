use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::io;
use std::io::prelude::*;

use crate::cfg::Cfg;
use crate::encoder::*;
use crate::utils;

use crate::rich::aes_encoder::AESEncoder;

#[cfg(feature = "ext2")]
use crate::rich::encoder2;

pub struct StackedEncoder2 {
    encoders: Vec<Box<dyn Encoder>>,
    checked: bool,
    ok: Cell<bool>,
}

pub fn aes_test_example() {
    let pwd = "hjs67CS#987fdc%VsDVDVBHJbxs7b34SX";
    let (aes, config) = AESEncoder::generate_with_password(pwd).ok().unwrap();
    let config_str = AESEncoder::password_settings_to_base64(&config);

    let mut note = b"An encrypted note".to_vec();
    aes.try_encode(&mut note).ok().unwrap();

    let parsed_config = AESEncoder::password_settings_from_base64(&config_str)
        .ok()
        .unwrap();
    let aes2 = AESEncoder::from_password(pwd, &parsed_config).ok().unwrap();

    aes2.try_decode(&mut note).ok().unwrap();
    assert_eq!(note, b"An encrypted note");

    eprintln!("[aes:config = {}]", config_str);
    eprintln!("[aes_test:ok]");
}

impl StackedEncoder2 {
    pub fn new(encoders: Vec<Box<dyn Encoder>>) -> Self {
        StackedEncoder2 {
            encoders: encoders,
            checked: true,
            ok: Cell::new(true),
        }
    }

    pub fn new_unchecked(encoders: Vec<Box<dyn Encoder>>) -> Self {
        StackedEncoder2 {
            encoders: encoders,
            checked: false,
            ok: Cell::new(true),
        }
    }

    pub fn from_str_spec_with_registry(
        spec: &str,
        registry: &EncoderRegistry,
    ) -> Result<Self, EncoderParseError> {
        let mut builder = StackedEncoder2::new(Vec::new());

        for token in spec.split('.') {
            let tag = token.trim().to_lowercase();
            if tag.is_empty() {
                continue;
            }

            match registry.get(&tag) {
                Some(factory) => {
                    let encoder = factory().unwrap();
                    builder.encoders.push(encoder);
                }
                None => return Err(EncoderParseError::UnknownEncoder(tag)),
            }
        }
        if builder.encoders.len() == 0 {
            builder.encoders.push(Box::new(Plain { log: true }));
            eprintln!("[spec_empty={:?}:using(plaintext)]", spec);
        }
        assert!(test_encoder(&builder).is_some());
        Ok(builder)
    }


    pub fn default_encoder_registry(cfg: &Cfg) -> EncoderRegistry {
        #[cfg(not(feature = "ext2"))]
        let mut registry: EncoderRegistry = HashMap::new();
        #[cfg(feature = "ext2")]
        let mut registry: EncoderRegistry = encoder2::default_encoder_registry(cfg);

        registry.insert("z".to_string(), Box::new(|| Some(Box::new(GzBytes::new()))));
        registry.insert(
            "b64".to_string(),
            Box::new(|| Some(Box::new(Base64Encoder::new()))),
        );

        let default_settings = "AYQCdFsP8H6At2Xzn3O+QL4="; 
        let use_stdin = cfg.has("-stdin");
        let use_file = cfg.keys.get("-fromfile").map(|x|x.clone()); 
        let settings = default_settings;
        let settings_bytes = AESEncoder::password_settings_from_base64(settings).ok().unwrap();
        registry.insert(
            "aes".to_string(),
            Box::new(move || {
                let key = read_key(use_stdin, &use_file).unwrap();
                AESEncoder::from_password(&key, &settings_bytes)
                    .map(|enc| Box::new(enc) as Box<dyn Encoder>)
                    .ok()
            }),
        );

        registry
    }
}

impl Encoder for StackedEncoder2 {
    fn encode(&self, data: &mut Vec<u8>) {
        let data_orig = if self.checked {
            Some(data.clone())
        } else {
            None
        };
        for encoder in &self.encoders {
            encoder.encode(data);
        }
        if let Some(original) = data_orig {
            let ok = test_decode(self, data, &original);
            self.ok.set(ok);
            println!("[decode_tested:{:?}]", self.ok.get());
        }
    }

    fn decode(&self, data: &mut Vec<u8>) {
        for encoder in self.encoders.iter().rev() {
            encoder.decode(data);
        }
    }
}

fn read_key(stdin_key: bool, use_file:&Option<String>) -> Option<String> {
    if let Some(keyfile) = use_file {
        if let Ok(bytes) = utils::from_file(keyfile) {
            String::from_utf8(bytes).ok().map(|x|x.trim().to_owned())
        } else {
            None
        }
    } else if stdin_key {
        let attempt1 = rpassword::prompt_password("..?").ok();
        let attempt2 = rpassword::prompt_password("....?").ok();
        if let Some(p1) = attempt1 && let Some(p2) = attempt2 {
            if p1 == p2 {
                return Some(p1)
            } 
        }  
        eprintln!("[passwords mismatched/invalid]");
        None
    } else {
        let key_from_env = env::var("KEY").ok();
        if !key_from_env.is_some() {
            eprintln!("[passwords could not be read from env]");
        }
        key_from_env
    }
}


