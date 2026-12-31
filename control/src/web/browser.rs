//! Optional browser check. Serve only static test data on loopback. No
//! production API, desktop session or audio device is available to this page.
use super::{Duration, Instant, Method, Result, Server, respond};
use crate::{eq, playback, presets};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Child, Command},
};

struct Firefox(Child);
impl Drop for Firefox {
    fn drop(&mut self) {
        // Give the browser time to stop and reap its content processes.
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.0.id().to_string())
                .status();
            for _ in 0..40 {
                if matches!(self.0.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sample() -> Value {
    let sink = json!({
        "running":true, "eligible":true, "streams_into_filter":1,
        "active_filter_channels":2, "filter_linked":true, "filtered_game":true,
        "stream_rates_hz":[48000],
        "stream_pcm":[{"sample_format":"S16LE","channels":2,"filtered":true,"rate_hz":48000}],
        "filter_rate_hz":48000,"profile":"eq-air","effective_profile":"eq-air",
        "rate_hz":48000,"channels":2,"sample_format":"F32P",
        "adaptive":true,"film":true,"algorithmic_delay_frames":4336,
        "reported_delay_frames":4336,"air_model_rate_hz":48000,
        "manual_eq":null,"eq_readable":true,"live_eq":true,
        "air_hold":"communication","peak_guard_recent":true
    });
    json!({
        "name":"Test output", "output_ref":"42.107","profile":"eq-air",
        "volume":68,"adaptive":true,"film":true,"preferred_adaptive":true,
        "air_choices":playback::Renderer::Film.choices(true), "rate_note":crate::rate_note(&sink,true),
        "eq_on":true,"air_on":true,"eq_detail":"Default",
        "presets":&presets::PRESETS[1..],
        "eq_model":{"centers_hz":eq::CENTERS,"q":eq::Q,"default_db":eq::BASE_DB},
        "sink":sink,"playback":playback::describe(&sink),"other_outputs":[]
    })
}

#[test]
#[ignore = "needs headless Firefox"]
fn dashboard_recovers_and_rejects_stale_gestures() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    fs::create_dir(home.join("profile"))?;
    fs::write(
        home.join("profile/user.js"),
        concat!(
            include_str!("../../../tests/browser-prefs.js"),
            "\nuser_pref(\"browser.dom.window.dump.enabled\", true);\n"
        ),
    )?;
    let events = home.join("events");
    let server = Server::http(("127.0.0.1", 0))?;
    let host = server.server_addr().to_string();
    fs::set_permissions(home, fs::Permissions::from_mode(0o700))?;
    let origin = format!("http://{host}");
    let mut launch = Some(super::launch_page(home, &origin, "fixture")?);
    let mut browser = Firefox(
        Command::new("firefox")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("TMPDIR", home)
            .env("XDG_RUNTIME_DIR", home)
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/bus", home.display()),
            )
            .env(
                "PULSE_SERVER",
                format!("unix:{}/pulse/native", home.display()),
            )
            .env("MOZ_HEADLESS", "1")
            .args(["--no-remote", "-headless", "-profile"])
            .arg(home.join("profile"))
            .arg(launch.as_ref().unwrap().path())
            .stdout(fs::File::create(&events)?)
            .spawn()?,
    );
    let html = include_str!("../index.html").replace(
        "<script src=\"/panel.js\"",
        "<script src=\"/fixture.js\" defer></script><script src=\"/panel.js\"",
    );
    let fixture = format!(
        "const mockSample = {}, offChoices = {}, plusChoices = {};\n{}",
        sample(),
        json!(playback::Renderer::Classic.choices(false)),
        json!(playback::Renderer::Adaptive.choices(true)),
        include_str!("fixture.js")
    );
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if let Some(req) = server.recv_timeout(Duration::from_millis(50))? {
            let path = req.url().to_owned();
            let header = |name: &'static str| {
                req.headers()
                    .iter()
                    .find(|h| h.field.equiv(name))
                    .map_or("", |h| h.value.as_str())
            };
            if !super::empty_request(&req) || header("Host") != host {
                respond(req, 403, "text/plain", String::new());
                continue;
            }
            if req.method() == &Method::Post
                && path == "/ready"
                && super::allowed(
                    &origin,
                    "fixture",
                    header("Host"),
                    header("Origin"),
                    header("X-Session"),
                )
            {
                if let Some(page) = launch.take() {
                    page.close()?;
                }
                respond(req, 200, "text/plain", String::new());
                continue;
            }
            if req.method() != &Method::Get {
                respond(req, 403, "text/plain", String::new());
                continue;
            }
            match path.as_str() {
                "/" => respond(req, 200, "text/html; charset=utf-8", html.clone()),
                "/panel.js" => respond(
                    req,
                    200,
                    "text/javascript",
                    include_str!("../panel.js").into(),
                ),
                "/fixture.js" => respond(req, 200, "text/javascript", fixture.clone()),
                _ => respond(req, 404, "text/plain", String::new()),
            }
        }
        let log = fs::read_to_string(&events)?;
        if let Some(msg) = log.lines().find_map(|s| s.strip_prefix("DASHBOARD ")) {
            return if msg == "pass" && launch.is_none() {
                Ok(())
            } else {
                Err(msg.to_owned().into())
            };
        }
        if browser.0.try_wait()?.is_some() {
            return Err("test browser closed early".into());
        }
    }
    Err("no dashboard test result from Firefox".into())
}
