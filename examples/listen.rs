//! Package the listening room with the same CC0 loop as the desktop controls.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [module, target] = args.as_slice() else {
        return Err("usage: listen DSP.wasm OUTPUT.html".into());
    };
    let wasm = fs::read(module)?;
    if !wasm.starts_with(b"\0asm") {
        return Err("expected a WebAssembly module".into());
    }
    let demo = fs::read("control/assets/minifunk.pcm")?;
    let page = fs::read_to_string("docs/listen.html.in")?;
    let notices = format!(
        "{}\n{}",
        fs::read_to_string("LICENSE")?,
        fs::read_to_string("THIRD_PARTY.txt")?
    )
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;");
    let html = page
        .replace("@@WASM@@", &STANDARD.encode(wasm))
        .replace("@@SAMPLE@@", &STANDARD.encode(demo))
        .replace("@@LICENSES@@", &notices);
    fs::write(target, html)?;
    Ok(())
}
