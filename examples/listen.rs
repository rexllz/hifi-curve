//! Package the listening room with the same CC0 loop as the desktop controls.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{env, fs};

fn module(path: &std::ffi::OsStr) -> Result<String, Box<dyn std::error::Error>> {
    let wasm = fs::read(path)?;
    if !wasm.starts_with(b"\0asm") {
        return Err("expected a WebAssembly module".into());
    }
    Ok(STANDARD.encode(wasm))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (primary, target, study) = match args.as_slice() {
        [primary, target] => (primary, target, String::new()),
        [primary, target, study] => (primary, target, module(study)?),
        _ => return Err("usage: listen DSP.wasm OUTPUT.html [HORIZON.wasm]".into()),
    };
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
        .replace("@@WASM@@", &module(primary)?)
        .replace("@@STUDY@@", &study)
        .replace("@@SAMPLE@@", &STANDARD.encode(demo))
        .replace("@@LICENSES@@", &notices);
    fs::write(target, html)?;
    Ok(())
}
