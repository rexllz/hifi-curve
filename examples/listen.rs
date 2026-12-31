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
    fs::write(target, package(primary, &study, &demo)?)?;
    Ok(())
}

fn package(
    primary: &std::ffi::OsStr,
    study: &str,
    demo: &[u8],
) -> Result<String, Box<dyn std::error::Error>> {
    let page = fs::read_to_string("docs/listen.html.in")?;
    let notices = format!(
        "{}\n{}",
        fs::read_to_string("LICENSE")?,
        fs::read_to_string("THIRD_PARTY.txt")?
    )
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;");
    Ok(page
        .replace("@@WASM@@", &module(primary)?)
        .replace("@@STUDY@@", study)
        .replace("@@SAMPLE@@", &STANDARD.encode(demo))
        .replace("@@LICENSES@@", &notices))
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/fixtures/firefox.rs"]
mod firefox;

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "build the neural WASM module first and install Firefox"]
fn listening_room_playback_and_route_changes() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir()?;
    let module = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
        .join("wasm32-unknown-unknown/release/hifi_curve.wasm");
    // Repeating the loop makes the excerpt slider available.
    let demo = fs::read("control/assets/minifunk.pcm")?.repeat(3);
    let mut html = package(module.as_os_str(), "", &demo)?;
    html.insert_str(
        html.rfind("</body>").expect("page body"),
        concat!(
            "<script>",
            include_str!("../tests/fixtures/listening-room.js"),
            "</script>"
        ),
    );
    let page = dir.path().join("room.html");
    fs::write(&page, html)?;
    let mut browser = firefox::Firefox::start(dir.path(), &page)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        if let Some(msg) = browser.message("ROOM ")? {
            return if msg == "pass" {
                Ok(())
            } else {
                Err(msg.into())
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("no listening room result from Firefox".into())
}
