use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::io;
use std::io::prelude::*;

use crate::cfg::Cfg;
use crate::encoder::*;
use crate::utils;

use crate::rich::aes_encoder::AESEncoder;

pub struct StackedEncoder2 {
    encoders: Vec<Box<dyn Encoder>>,
    checked: bool,
    ok: Cell<bool>,
}

pub fn test_decode<T: Encoder>(encoder: &T, encoded: &Vec<u8>, data_orig: &Vec<u8>) -> bool {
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

    pub fn from_cfg(cfg: &Cfg, spec: &String) -> Result<Self, EncoderParseError> {
        let empty_spec = "".to_string();
        let spec = if spec.len() == 0 {
            cfg.keys.get("-spec").unwrap_or(&empty_spec)
        } else {
            spec
        };
        let mut builder = StackedEncoder2::new(Vec::new());
        let tokens = spec.split('.');
        for token in tokens {
            let tag = token.trim().to_lowercase();
            if !tag.is_empty() {
                match tag.as_str() {
                    "z" => {
                        builder.encoders.push(Box::new(GzBytes::new()));
                    }
                    "b64" => {
                        builder.encoders.push(Box::new(Base64Encoder::new()));
                    }
                    "aes" => {
                        panic!("unimplemented");
                    }
                    _ => return Err(EncoderParseError::UnknownEncoder(tag.to_string())),
                }
            }
        }
        if builder.encoders.len() == 0 {
            builder.encoders.push(Box::new(Plain { log: true }));
            eprintln!("[spec_empty={:?}:using(plaintext)]", spec);
        }
        let test_str = "hello world";
        let orig = test_str.as_bytes().to_vec();
        let mut encoded = orig.clone();
        builder.encode(&mut encoded);
        let tested = test_decode(&builder, &encoded, &orig);
        if let Some(debug) = env::var_os("DEBUG") {
            if debug == "1" {
                eprintln!("====\ntest:{} {:?}", spec, test_str);
                eprintln!("orig:{:?}", orig);
                eprintln!("encoded:{:?}", encoded);
                eprintln!("ok:{:?}\n====\n", tested);
            }
        };
        assert!(tested);
        Ok(builder)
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
        Ok(builder)
    }

    pub fn default_encoder_registry(cfg: &Cfg) -> EncoderRegistry {
        let mut registry: EncoderRegistry = HashMap::new();

        registry.insert("z".to_string(), Box::new(|| Some(Box::new(GzBytes::new()))));
        registry.insert(
            "b64".to_string(),
            Box::new(|| Some(Box::new(Base64Encoder::new()))),
        );

        let use_stdin = cfg.has("-stdin");
        registry.insert(
            "aes".to_string(),
            Box::new(move || {
                let key = read_key(use_stdin);
                let settings: &[u8] = &[];
                AESEncoder::from_password(&key, settings)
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

fn read_key(stdin_key: bool) -> String {
    if stdin_key {
        let mut input = String::new();
        io::stdin().read_line(&mut input).ok().unwrap();
        let trimmed_len = input.trim_end().len();
        input.truncate(trimmed_len);
        input
    } else {
        env::var("KEY").ok().unwrap()
    }
}


