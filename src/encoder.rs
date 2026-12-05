use crate::cfg::Cfg;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use base64::{Engine as _, engine::general_purpose};

use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::io::prelude::*;
use std::io::{Read, Write};

pub type EncoderBuilder = Box<dyn Fn() -> Option<Box<dyn Encoder>>>;
pub type EncoderRegistry = HashMap<String, EncoderBuilder>;

// to do: unpdate trait to return Result
pub trait Encoder {
    fn encode(&self, data: &mut Vec<u8>);
    fn decode(&self, data: &mut Vec<u8>);
}

pub trait Encoder2 {
    fn encode(&self, data: &Vec<u8>) -> Result<Vec<u8>, ()>;
    fn decode(&self, data: &Vec<u8>) -> Result<Vec<u8>, ()>;
    fn state() -> String {
        "".to_owned()
    }
}

pub struct Plain {
    pub log: bool,
}

impl Encoder for Plain {
    fn encode(&self, _data: &mut Vec<u8>) {}
    fn decode(&self, _data: &mut Vec<u8>) {}
}

use std::fmt;

#[derive(Debug)]
pub enum EncoderParseError {
    UnknownEncoder(String),
}

impl fmt::Display for EncoderParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EncoderParseError::UnknownEncoder(name) => {
                write!(f, "Unknown encoder identifier: '{name}'")
            }
        }
    }
}

impl std::error::Error for EncoderParseError {}

pub struct GzBytes {
    log: bool,
}

impl GzBytes {
    pub fn new() -> GzBytes {
        GzBytes { log: true }
    }

    // https://github.com/rust-lang/flate2-rs
    fn gzdecode(&self, bytes: &Vec<u8>) -> std::io::Result<Vec<u8>> {
        let mut decoder = GzDecoder::new(bytes.as_slice());
        let mut buffer = Vec::new();
        decoder.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    fn gzencode(&self, bytes: &Vec<u8>) -> std::io::Result<Vec<u8>> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&bytes)?;
        let encoded = encoder.finish()?;
        Ok(encoded)
    }
}

impl Encoder for GzBytes {
    fn encode(&self, data: &mut Vec<u8>) {
        if let Ok(bytes) = self.gzencode(data) {
            *data = bytes;
        } else {
            if self.log {
                eprintln!("[gzencode_fail]");
            }
            let empty = Vec::new();
            *data = empty
        }
    }
    fn decode(&self, data: &mut Vec<u8>) {
        let decoded = self.gzdecode(data);
        if let Ok(bytes) = decoded {
            *data = bytes;
        } else {
            if self.log {
                eprintln!("[gzdecode_fail] {:?} {:?}", decoded, data);
            }
            let empty = Vec::new();
            *data = empty
        }
    }
}

pub struct Base64Encoder {
    log: bool,
}

impl Base64Encoder {
    pub fn new() -> Self {
        Base64Encoder { log: true }
    }

    pub fn with_log(log: bool) -> Self {
        Base64Encoder { log }
    }
}

impl Encoder for Base64Encoder {
    fn encode(&self, data: &mut Vec<u8>) {
        let encoded_string = general_purpose::STANDARD.encode(&data);
        *data = encoded_string.into_bytes();
    }

    fn decode(&self, data: &mut Vec<u8>) {
        match general_purpose::STANDARD.decode(&data) {
            Ok(decoded_bytes) => *data = decoded_bytes,
            Err(err) => {
                if self.log {
                    eprintln!("[base64decode_fail] {:?}", err);
                }
                data.clear();
            }
        }
    }
}

pub struct StackedEncoder {
    encoders: Vec<Box<dyn Encoder>>,
}

impl StackedEncoder {
    pub fn new(encoders: Vec<Box<dyn Encoder>>) -> Self {
        StackedEncoder { encoders }
    }

    pub fn default_encoder_registry(_cfg: &Cfg) -> EncoderRegistry {
        let mut registry: EncoderRegistry = HashMap::new();
        registry.insert("z".to_string(), Box::new(|| Some(Box::new(GzBytes::new()))));
        registry.insert(
            "b64".to_string(),
            Box::new(|| Some(Box::new(Base64Encoder::new()))),
        );
        registry
    }

    pub fn from_str_spec_with_registry(
        spec: &str,
        registry: &EncoderRegistry,
    ) -> Result<Self, EncoderParseError> {
        let mut builder = StackedEncoder::new(Vec::new());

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
}

impl Encoder for StackedEncoder {
    fn encode(&self, data: &mut Vec<u8>) {
        for encoder in &self.encoders {
            encoder.encode(data);
        }
    }

    fn decode(&self, data: &mut Vec<u8>) {
        for encoder in self.encoders.iter().rev() {
            encoder.decode(data);
        }
    }
}


pub fn test_decode(encoder: &dyn Encoder, encoded: &Vec<u8>, data_orig: &Vec<u8>) -> bool {
    let mut decoded = encoded.clone();
    encoder.decode(&mut decoded);
    if decoded.len() != data_orig.len() {
        false
    } else {
        for (index, e) in decoded.iter().enumerate() {
            let di = unsafe { data_orig.get_unchecked(index) };
            if di != e {
                println!("{}:{}", e, di);
                return false;
            }
        }
        true
    }
}

pub fn test_encoder<T: Encoder>(builder: &T) -> Option<()> {
    let test_str = "hello world";
    let orig = test_str.as_bytes().to_vec();
    let mut encoded = orig.clone();
    builder.encode(&mut encoded);
    let tested = test_decode(builder, &encoded, &orig);
    if let Some(debug) = env::var_os("DEBUG") {
        if debug == "1" {
            eprintln!("====\ntest:{:?}", test_str);
            eprintln!("orig:{:?}", orig);
            eprintln!("encoded:{:?}", encoded);
            eprintln!("ok:{:?}\n====\n", tested);
        }
    };
    assert!(tested);
    Some(())
}

