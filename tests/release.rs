//! Public installation instructions must point to the same build as the controls.
use std::{fs, path::Path};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "https://github.com/rexllz/otofex";

#[test]
fn desktop_components_ship_together() {
    for manifest in ["control/Cargo.toml", "noctalia/hifi-curve/plugin.toml"] {
        let text = fs::read_to_string(manifest).unwrap();
        let version = text.lines().find(|line| line.starts_with("version = "));
        assert_eq!(
            version,
            Some(format!("version = \"{VERSION}\"").as_str()),
            "{manifest}"
        );
    }
}

#[test]
fn quick_starts_download_and_install_the_current_bundle() {
    let bundle = format!("hifi-curve-{VERSION}-linux-x86_64");
    let release = format!("{REPO}/releases/download/v{VERSION}");
    let controls = include_str!("../docs/controls.md");
    assert!(controls.contains(&format!("url={release}\nfile={bundle}.tar.gz\n")));
    assert!(controls.contains(&format!("cd {bundle}\n./install.sh --prebuilt")));
    for file in ["README.md", "site/index.html", "README.zh.md"] {
        if file == "README.zh.md" && !Path::new(file).exists() {
            continue;
        }
        let text = fs::read_to_string(file).unwrap();
        for expected in [
            format!("{release}/{bundle}.tar.gz"),
            format!("tar -xzf {bundle}.tar.gz"),
            format!("./{bundle}/install.sh --prebuilt"),
            format!("git clone --depth 1 {REPO}.git"),
            "cd otofex ".to_owned(),
        ] {
            assert!(text.contains(&expected), "{file} is missing {expected}");
        }
        for link in text.split("/releases/download/").skip(1) {
            assert!(
                link.starts_with(&format!("v{VERSION}/{bundle}.tar.gz")),
                "outdated download in {file}"
            );
        }
    }
}
