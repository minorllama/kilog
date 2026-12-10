# KiloG
<p>
<a href="#wip"><img src="https://img.shields.io/badge/status-work_in_progress-ea7233?style=flat&labelColor=555555" alt="Open to full-time roles and contracts"></a>
</p>

A minimal GUI texteditor that's a wrapper around an `egui` frame. Initially started a GUI version of [kilo](https://github.com/antirez/kilo), [kilo-rs](https://github.com/arminha/kilo-rs).
Now intended to be *human* hackable.
Build with: 
```bash
 CTIME="$(date '+%m-%d-%y-%H.%M.%S')" cargo build --release
./target/release/kilog -h
            ./target/release/kilog -gbuf:1.z -spec:z             
```

The default builds the [minimal](https://github.com/minorllama/kilog/tree/main/src/minimal) module which is meant to have a small footprint in the spirit of `kilo` project. The `--feature=rich` builds a version, [rich](https://github.com/minorllama/kilog/tree/main/src/rich), that provides some additional utilities,   

The compile time is saved in the binary. The `-spec:z` specifies input/output encoder for the file, see [encoder.rs](src/encoder.rs): `z` specifies that the file content is compressed.

A pdfviewer that uses the same decoding spec works through `-pdfview` on building `--features=pdfview`, 
```
	./target/release/kilog -pdfview:./zktorch.2507.07031v2.pdf
```

There's experimental support, with `cargo build --features=rich`, for AES256-GCM encoder in `rich` module, see [aes_encoder.rs](https://github.com/minorllama/kilog/blob/main/src/rich/aes_encoder.rs); example: 
```bash
DEBUG=1 ./target/debug/kilog -spec:aes -gbuf:1 -stdin
```
`-stdin` asks for password from stdin using [rpassword](https://docs.rs/rpassword/latest/rpassword/) crate.
The spec is stackable: `./target/release/kilog -gbuf:./2 -spec:aes.z -stdin`, will run through `aes` and then `z`. 




 ![authpr](https://raw.githubusercontent.com/minorllama/ml-notebooks/refs/heads/main/assets/author.svg)

<p>
  <a href="#what-im-looking-for"><img src="https://img.shields.io/badge/open_to-full--time_roles_%26_contracts-ea7233?style=flat&labelColor=555555" alt="Open to full-time roles and contracts"></a>
</p>


