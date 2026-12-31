//! One loopback listener per browser launch. The random fragment never enters
//! the HTTP request line. Check the browser origin and session on every API call.
use super::{Result, action};
use serde_json::json;
use std::{
    fs::File,
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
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

pub fn serve() -> Result<()> {
    let server = Server::http(("127.0.0.1", 0))?;
    let host = server.server_addr().to_string();
    let origin = format!("http://{host}");
    let mut bytes = [0; 24];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let mut opener = Command::new("xdg-open")
        .arg(format!("{origin}/#{key}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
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
        if header("Host") != host || req.body_length().unwrap_or(0) > 0 {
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
