//! Package the offline listening room. Optional third argument supplies the
//! credited CC0 BaDoink demo. A fourth may supply a localized HTML template.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{env, fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if !(2..=4).contains(&args.len()) {
        return Err("usage: listen DSP.wasm OUTPUT.html [BADOINK.wav] [LOCALIZED_TEMPLATE]".into());
    }
    let wasm = fs::read(&args[0])?;
    if !wasm.starts_with(b"\0asm") {
        return Err("expected a WebAssembly module".into());
    }
    let demo = match args.get(2) {
        Some(p) if p != "-" => fs::read(p)?,
        _ => Vec::new(),
    };
    let page = fs::read_to_string(
        args.get(3)
            .map(Path::new)
            .unwrap_or_else(|| Path::new("docs/listen.html.in")),
    )?;
    let notices = fs::read_to_string("THIRD_PARTY.txt")?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let html = page
        .replace("@@WASM@@", &STANDARD.encode(&wasm))
        .replace("@@SAMPLE@@", &STANDARD.encode(&demo))
        .replace("@@LICENSES@@", &notices);
    fs::write(&args[1], html)?;
    Ok(())
}
