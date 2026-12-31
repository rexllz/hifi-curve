//! Maintainer-only acquisition. Normal builds need neither Git nor the archive.
use std::{fs, io, path::Path, process::Command};
const INDEX: &str = "data/autoeq.tsv";
const LOCK: &str = "data/autoeq.lock";

fn output(cmd: &mut Command) -> io::Result<String> {
    let result = cmd.output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            cmd.get_program().to_string_lossy(),
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn digest(path: &Path) -> io::Result<String> {
    let text = output(Command::new("sha256sum").arg(path))?;
    Ok(text
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::other("missing digest"))?
        .to_string())
}

fn check_archive(lock: &str, revision: &str, hash: &str) -> io::Result<()> {
    let mut lines = lock.lines();
    let pin = lines
        .next()
        .and_then(|s| s.strip_prefix("revision "))
        .ok_or_else(|| io::Error::other("missing revision"))?;
    if pin == revision && lines.next() != Some(format!("archive-sha256 {hash}").as_str()) {
        return Err(io::Error::other("archive changed under an existing pin"));
    }
    Ok(())
}

pub fn run(check: bool) -> io::Result<()> {
    let revision = output(Command::new("git").args(["rev-parse", "--verify", ":upstream/AutoEq"]))?;
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::other("invalid AutoEq commit"));
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let download = |file: &str, dest: &Path| -> io::Result<()> {
        let url =
            format!("https://raw.githubusercontent.com/jaakkopasanen/AutoEq/{revision}/{file}");
        output(
            Command::new("curl")
                .args([
                    "-q",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--retry",
                    "3",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "33554432",
                    &url,
                    "-o",
                ])
                .arg(dest),
        )?;
        Ok(())
    };
    let license = dir.join("LICENSE");
    download("LICENSE", &license)?;
    if fs::read(license)? != include_bytes!("../../data/AutoEq-LICENSE.txt") {
        return Err(io::Error::other(
            "upstream license changed, review it before updating",
        ));
    }
    let archive = dir.join("results.zip");
    download("results/hesuvi.zip", &archive)?;
    let hash = digest(&archive)?;
    let lock = fs::read_to_string(LOCK)?;
    check_archive(&lock, &revision, &hash)?;
    let extracted = dir.join("input");
    fs::create_dir(&extracted)?;
    output(
        Command::new("bsdtar")
            .current_dir(&extracted)
            .args(["--no-same-owner", "--no-same-permissions", "-xf"])
            .arg(&archive)
            .arg("eq/*"),
    )?;
    let table = dir.join("new.tsv");
    let mut bytes = Vec::new();
    super::compile(&extracted.join("eq"), &mut bytes)?;
    let rows = bytes.iter().filter(|&&b| b == b'\n').count();
    if !(7000..=50000).contains(&rows) {
        return Err(io::Error::other(
            "unexpected index size, review upstream format",
        ));
    }
    fs::write(&table, &bytes)?;
    let next = format!(
        "revision {revision}\narchive-sha256 {hash}\nindex-sha256 {}\n",
        digest(&table)?
    );
    eprintln!(
        "AutoEq {revision}: {rows} lookup keys, {} bytes",
        bytes.len()
    );
    if check {
        if next != lock || fs::read(INDEX)? != bytes {
            return Err(io::Error::other("stale AutoEq files, run --refresh"));
        }
    } else {
        fs::write(INDEX, bytes)?;
        fs::write(LOCK, next)?;
    }
    Ok(())
}

#[test]
fn changed_bytes_require_a_new_revision() {
    let old = "revision abc\narchive-sha256 123\n";
    assert!(check_archive(old, "abc", "123").is_ok());
    assert!(check_archive(old, "abc", "456").is_err());
    assert!(check_archive(old, "def", "456").is_ok());
}
