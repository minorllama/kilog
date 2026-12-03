use kilog::cfg::Cfg;
use kilog::encoder::Encoder;
use kilog::utils;

use std::{env, fs};

#[cfg(feature = "rich")]
use kilog::rich::gbuffer;

#[cfg(feature = "rich")]
use kilog::rich::encoder_ext::{StackedEncoder2, aes_test_example};

#[cfg(not(feature = "rich"))]
use kilog::encoder::StackedEncoder as StackedEncoder2;

#[cfg(not(feature = "rich"))]
use kilog::minimal::gbuffer;

#[cfg(feature = "pdfview")]
use kilog::pdfview;

const CTIME: &'static str = match option_env!("CTIME") {
    Some(value) => value,
    None => "[unknown]",
};

fn main() {
    let args: Vec<String> = env::args().collect();
    let cfg = Cfg::from_vec(&args);

    let empty_spec = "".to_owned();
    let registry = StackedEncoder2::default_encoder_registry(&cfg);

    if cfg.has("-gbuf") {
        let read_write_spec = cfg.keys.get("-spec").unwrap_or(&empty_spec);
        let encoder = StackedEncoder2::from_str_spec_with_registry(read_write_spec, &registry)
            .ok()
            .unwrap();
        
        gbuffer::main(&cfg, Box::new(encoder))
    } else if cfg.has("-pipe") {
        let read_spec = cfg.keys.get("-r").unwrap();
        let write_spec = cfg.keys.get("-w").unwrap();
        let decoder = StackedEncoder2::from_str_spec_with_registry(read_spec, &registry)
            .ok()
            .unwrap();
        let encoder = StackedEncoder2::from_str_spec_with_registry(write_spec, &registry)
            .ok()
            .unwrap();
        let infile = cfg.keys.get("-pipe").unwrap();
        let data = {
            let mut buffer: Vec<u8> = fs::read(infile).unwrap();
            decoder.decode(&mut buffer);
            encoder.encode(&mut buffer);
            buffer
        };
        if let Some(outfile) = cfg.keys.get("-out") {
            let write_status = utils::to_file(outfile, &data);
            if !write_status.is_ok() {
                eprintln!("[write_failed:{}]", outfile);
            }
        } else {
            let text = String::from_utf8(data).unwrap();
            println!("{}", text);
        }
    } else if cfg.has("-experiment") {
        if cfg.has("-aes") {
            #[cfg(feature = "rich")]
            aes_test_example();
        } else if cfg.has("-bytes") {
            for e in &cfg.values {
                println!("{:?} {:?}", e, e.as_bytes().to_vec())
            }
        }
    } else {
        #[cfg(feature = "pdfview")]
        if cfg.has("-pdfview") {
            let encoder =
                StackedEncoder2::from_str_spec(cfg.keys.get("-spec").unwrap_or(&"".to_string()))
                    .unwrap();
            let f = cfg.keys.get("-pdfview").unwrap();
            let fread = utils::from_file(f);
            if !fread.is_ok() {
                eprintln!("[? {:?}]", &fread);
            } else {
                let data_read: Option<Vec<u8>> = fread.ok();
                if let Some(mut data) = data_read {
                    encoder.decode(&mut data);
                    let _ = pdfview::pdfview(data);
                } else {
                    eprintln!("[? {:?}]", f);
                }
            }
            return;
        }

        println!("compiled:{}", CTIME);
        let usage = " ./target/release/kilog -gbuf:1.z -spec:z ";
        if cfg.has("-h") {
            println!("{}", usage);
        }
    }
}
