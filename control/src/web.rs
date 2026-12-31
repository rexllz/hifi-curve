//! One loopback listener per browser launch. The random fragment never enters
//! the HTTP request line. Check the browser origin and session on every API call.
use super::{Result, action};
use serde_json::json;
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use tiny_http::{Header, Method, Request, Response, Server};

fn allowed(origin: &str, key: &str, host: &str, sent_origin: &str, sent_key: &str) -> bool {
    origin == format!("http://{host}") && origin == sent_origin && key == sent_key
}

fn respond(req: Request, code: u16, kind: &str, body: String) {
    let mut resp = Response::from_string(body).with_status_code(code);
    for (name, value) in [
        ("Content-Type", kind),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        (
            "Content-Security-Policy",
            "default-src 'none'; style-src 'unsafe-inline'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ] {
        resp.add_header(Header::from_bytes(name, value).unwrap());
    }
    let _ = req.respond(resp);
}

// Only a random file path crosses the desktop launcher. Keep the fragment
// out of command lines, HTTP request targets and the browser's back stack.
fn launch_page(dir: &Path, origin: &str, key: &str) -> Result<NamedTempFile> {
    let meta = fs::symlink_metadata(dir)?;
    // SAFETY: geteuid has no arguments and returns the current effective UID.
    let uid = unsafe { libc::geteuid() };
    if !dir.is_absolute() || !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err("A private XDG_RUNTIME_DIR is required to open the dashboard.".into());
    }
    let mut page = tempfile::Builder::new()
        .prefix("hifi-control-")
        .suffix(".html")
        .tempfile_in(dir)?;
    // Both values are generated here from a loopback socket and hex digits.
    write!(
        page,
        r#"<!doctype html><meta charset="utf-8"><meta name="referrer" content="no-referrer"><title>Hi-Fi Curve</title><script>location.replace("{origin}/#{key}")</script>"#
    )?;
    page.flush()?;
    Ok(page)
}

fn empty_request(req: &Request) -> bool {
    // tiny_http also returns None for ordinary GETs with no length field.
    // Require an absent or explicitly empty body without transfer coding.
    req.body_length().is_none_or(|n| n == 0)
        && !req.headers().iter().any(|h| {
            h.field.equiv("Transfer-Encoding")
                || (h.field.equiv("Content-Length") && h.value.as_str() != "0")
        })
}

pub fn serve() -> Result<()> {
    let server = Server::http(("127.0.0.1", 0))?;
    let host = server.server_addr().to_string();
    let origin = format!("http://{host}");
    let mut bytes = [0; 24];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or("Missing XDG_RUNTIME_DIR")?;
    let launch = launch_page(Path::new(&runtime), &origin, &key)?;
    let mut opener = Command::new("xdg-open")
        .arg(launch.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut page = Some(launch);
    let mut last = Instant::now();
    let idle = Duration::from_secs(180);
    while let Some(req) = server.recv_timeout(idle.saturating_sub(last.elapsed()))? {
        let _ = opener.try_wait()?;
        let header = |name: &'static str| {
            req.headers()
                .iter()
                .find(|h| h.field.equiv(name))
                .map(|h| h.value.as_str())
                .unwrap_or("")
        };
        if header("Host") != host || !empty_request(&req) {
            respond(req, 403, "text/plain", "Denied".into());
            continue;
        }
        match (req.method(), req.url()) {
            (Method::Get, "/") => respond(
                req,
                200,
                "text/html; charset=utf-8",
                include_str!("index.html").into(),
            ),
            (Method::Get, "/panel.js") => respond(
                req,
                200,
                "text/javascript; charset=utf-8",
                include_str!("panel.js").into(),
            ),
            (Method::Post, path)
                if path.starts_with("/api/")
                    && allowed(
                        &origin,
                        &key,
                        header("Host"),
                        header("Origin"),
                        header("X-Session"),
                    ) =>
            {
                if let Some(launch) = page.take() {
                    launch.close()?;
                }
                last = Instant::now();
                let (code, value) = match action(&path[5..]) {
                    Ok(state) => (200, state),
                    Err(e) => (400, json!({"error":e.to_string()})),
                };
                respond(req, code, "application/json", value.to_string());
            }
            _ => respond(req, 403, "text/plain", "Denied".into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod browser;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpStream, os::unix::fs::PermissionsExt};

    #[test]
    fn launch_file_is_private_and_removed_on_close_or_drop() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let create = || launch_page(dir, "http://127.0.0.1:1234", "fixture");
        fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(create().is_err());
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        for close in [true, false] {
            let page = create().unwrap();
            let path = page.path().to_owned();
            assert_eq!(page.as_file().metadata().unwrap().mode() & 0o777, 0o600);
            assert!(
                !path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains("fixture")
            );
            if close {
                page.close().unwrap();
            } else {
                drop(page);
            }
            assert!(!path.exists());
        }
    }

    #[test]
    fn only_bodyless_requests_reach_the_dashboard() {
        let server = Server::http(("127.0.0.1", 0)).unwrap();
        for (start, body, expected) in [
            ("GET /", "\r\n", true),
            ("POST /api/status", "Content-Length: 0\r\n\r\n", true),
            ("POST /api/status", "Content-Length: 1\r\n\r\nx", false),
            (
                "POST /api/status",
                "Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
                false,
            ),
        ] {
            let mut client = TcpStream::connect(server.server_addr().to_ip().unwrap()).unwrap();
            write!(
                client,
                "{start} HTTP/1.1\r\nHost: {}\r\n{body}",
                server.server_addr()
            )
            .unwrap();
            let req = server
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap();
            assert_eq!(empty_request(&req), expected, "{start}");
            respond(req, 200, "text/plain", String::new());
        }
    }

    #[test]
    fn require_loopback_origin_and_session() {
        let host = "127.0.0.1:1234";
        let origin = "http://127.0.0.1:1234";
        assert!(allowed(origin, "x", host, origin, "x"));
        assert!(!allowed(origin, "x", host, origin, ""));
        assert!(!allowed(origin, "x", host, "null", "x"));
        assert!(!allowed(origin, "x", "other.test:1234", origin, "x"));
    }
}
