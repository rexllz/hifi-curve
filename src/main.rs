mod autoeq;
mod bluetooth;
mod format;
mod graph;
mod host;
mod service;
use hifi_curve::{Profile, live_eq};
use std::{env, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "Hi-Fi Curve — stereo playback on PipeWire + WirePlumber

  hifi-curve --autoeq-license             Show the embedded AutoEq notice
  hifi-curve status [--json]              Inspect actual routing and PCM rates
  hifi-curve run [PROFILE] [--adaptive|--film] [--high-rate] [--eq=dB,dB,dB,dB,dB]
                                         Run until Ctrl+C, with no saved changes
  hifi-curve on [PROFILE] [--adaptive] [--high-rate]   Enable the installed user service
  hifi-curve off                          Stop it and disable autostart

Effects
  auto        Shortcut for eq-air --adaptive --high-rate
  eq          Automatic device match or mild five-band EQ (default)
  air-only    CPU high-band synthesis at 48 kHz by default
  eq-air      Air followed by EQ, EQ alone at unsupported Air rates

The optional run EQ sets 130, 350, 2300, 5000 and 10000 Hz (-4 to +4 dB).
Use --adaptive with air-only or eq-air to follow the actual spectrum and
playback route without requesting a clock change. Legacy modes still work.
Use --film in place of --adaptive for an experimental two-stage session.
Allow 90–94 ms of DSP delay for every filtered app, even while Air waits.
For games and other interactive playback choose --adaptive (5–9 ms).

High-rate mode suggests up to 192 kHz on capable wired devices. The graph
makes the final choice. It also enables Air at 44.1, 88.2, 96, 176.4 and
192 kHz with air-only or eq-air. Normal mode follows the graph rate.";

fn settings(args: &[String]) -> Result<(Profile, bool)> {
    let mut mode = None;
    let mut high = false;
    for arg in args {
        if arg == "--high-rate" && !high {
            high = true;
        } else if mode.is_none() {
            let profile = Profile::ALL
                .into_iter()
                .find(|p| p.name() == arg && *p != Profile::Bypass)
                .ok_or_else(|| format!("unknown profile {arg}"))?;
            if !profile.available() {
                return Err("air requires a build with --features neural".into());
            }
            mode = Some(profile);
        } else {
            return Err("unexpected argument. See --help".into());
        }
    }
    let profile = mode.unwrap_or(Profile::Eq);
    if high && matches!(profile, Profile::Air | Profile::Game) {
        return Err("Use eq, air-only or eq-air for high-rate playback".into());
    }
    Ok((profile, high))
}

fn options(args: &[String]) -> Result<(Profile, bool, bool)> {
    let mut args = args.to_vec();
    let adaptive = if args == ["auto"] {
        args = vec!["eq-air".into(), "--high-rate".into()];
        true
    } else if let Some(i) = args.iter().position(|s| s == "--adaptive") {
        args.remove(i);
        true
    } else {
        false
    };
    let (profile, high) = settings(&args)?;
    if adaptive && !matches!(profile, Profile::AirOnly | Profile::EqAir) {
        return Err("Use --adaptive with air-only or eq-air".into());
    }
    Ok((profile, high, adaptive))
}

// Film is an explicit foreground/session trial. Keep it out of the
// persistent service parser and the automatic low-latency shortcut.
fn run_options(args: &mut [String]) -> Result<(Profile, bool, bool, bool)> {
    let film = args.iter().any(|s| s == "--film");
    if film {
        if !args
            .iter()
            .any(|s| matches!(s.as_str(), "eq-air" | "air-only"))
        {
            return Err("Use --film with air-only or eq-air".into());
        }
        for flag in args.iter_mut().filter(|s| *s == "--film") {
            *flag = "--adaptive".into();
        }
    }
    let (mode, high, adaptive) = options(args)?;
    Ok((mode, high, adaptive, film))
}

fn air_summary(node: &serde_json::Value) -> Option<String> {
    let renderer = if node["film"] == true {
        "Film"
    } else if node["adaptive"] == true {
        "Air+ (Air 2)"
    } else if node["classic_meter"] == true {
        "Air (Classic)"
    } else {
        return None;
    };
    if let Some(reason) = node["air_hold"].as_str() {
        return Some(format!("{renderer}  held ({reason})"));
    }
    let meter = &node["air_status"];
    let Some(state) = meter["state"].as_str() else {
        return Some(format!(
            "{renderer}  waiting for a supported, active playback path"
        ));
    };
    let edge = meter["edge_hz"]
        .as_u64()
        .map(|v| format!("  estimated edge {v} Hz"))
        .unwrap_or_default();
    let addition = meter["addition_db"]
        .as_f64()
        .map(|v| format!("  addition {v:.1} dB relative to input"))
        .unwrap_or_default();
    Some(format!(
        "{renderer}  {state}{edge}  ceiling {} Hz  recent activity {}%{addition}",
        meter["ceiling_hz"], meter["activity_percent"]
    ))
}

fn status(json: bool) -> Result<()> {
    let report = graph::observe(None)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    let outputs = report["outputs"]
        .as_array()
        .ok_or("missing graph summary")?;
    if outputs.is_empty() {
        println!("No hardware playback outputs found.");
    }
    for node in outputs {
        let state = if node["running"] == true {
            "running"
        } else {
            "idle"
        };
        let rate = node["rate_hz"]
            .as_u64()
            .map_or_else(|| "rate pending".to_string(), |r| format!("{r} Hz"));
        let mode = node["profile"]
            .as_str()
            .unwrap_or(if node["eligible"] == true {
                "off"
            } else {
                "skipped"
            });
        let effective = node["effective_profile"].as_str().unwrap_or(mode);
        let fallback = if mode != effective {
            format!(" (using {effective})")
        } else {
            String::new()
        };
        let rates = node["stream_rates_hz"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_u64())
            .map(|r| r.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let source = if rates.is_empty() {
            String::new()
        } else {
            format!("  inputs {rates} Hz")
        };
        let filter = node["filter_rate_hz"]
            .as_u64()
            .map_or_else(String::new, |hz| {
                let via = if node["filter_rate_source"] == "driver" {
                    " via driver"
                } else {
                    ""
                };
                format!("  filter {hz} Hz{via}")
            });
        let delay = match (
            node["algorithmic_delay_frames"].as_u64(),
            node["reported_delay_frames"].as_u64(),
        ) {
            (Some(a), Some(b)) if a == b => format!("  DSP {a} frames (confirmed)"),
            (Some(a), Some(b)) => format!("  DSP {a} frames (server reports {b})"),
            (Some(a), None) => format!("  DSP {a} frames (estimate)"),
            (None, Some(b)) => format!("  server reports {b} frames"),
            _ => String::new(),
        };
        let model = node["air_model_rate_hz"]
            .as_u64()
            .map_or_else(String::new, |hz| format!("  Air model {hz} Hz"));
        let transport = node["bluetooth_codec"]
            .as_str()
            .and_then(bluetooth::codec)
            .map_or_else(String::new, |codec| format!("  Bluetooth {codec}"));
        let preference = if node["eligible"] != true {
            "unsupported playback layout or call profile".to_string()
        } else if node["wireless"] == true {
            "Bluetooth, no rate request".to_string()
        } else if let Some(hz) = node["best_high_rate_hz"].as_u64() {
            format!("available rate request {hz} Hz")
        } else {
            "no high-rate stereo format advertised".to_string()
        };
        println!(
            "Output {}  {state}  {rate}  {mode}{fallback}{source}{filter}{model}{delay}{transport}  |  {preference}\n  {} stream(s) into filter, {} active return channel(s), {} direct stream(s)",
            node["id"],
            node["streams_into_filter"],
            node["active_filter_channels"],
            node["direct_streams"]
        );
        if node["filtered_game"] == true
            && node["film"] == true
            && node["algorithmic_delay_frames"]
                .as_u64()
                .is_some_and(|n| n > 0)
        {
            println!(
                "  Game audio is using Film buffering. Select Air or Air+ for a shorter delay."
            );
        }
        if node["peak_guard_recent"] == true {
            println!(
                "  Peak guard recently scaled an overflowing frame. Try less EQ boost or a lower player level."
            );
        }
        if let Some(summary) = air_summary(node) {
            println!("  {summary}");
        }
    }
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let tail = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("--autoeq-license") => {
            print!("{}", include_str!("../data/AutoEq-LICENSE.txt"));
            Ok(())
        }
        Some("--version") => {
            println!(
                "Hi-Fi Curve {} (neural: {1}, multirate: {1}, adaptive: {1}, film: {1}, {2})",
                env!("CARGO_PKG_VERSION"),
                cfg!(feature = "neural"),
                live_eq::CAPABILITY
            );
            Ok(())
        }
        Some("status") if tail.is_empty() || tail == ["--json"] => status(!tail.is_empty()),
        Some("run") => {
            let mut arguments = tail.to_vec();
            // Only the session controller supplies the optional launch ID.
            let session = arguments
                .iter()
                .position(|s| s.starts_with(live_eq::ARG))
                .map(|i| {
                    live_eq::Session::parse(&arguments.remove(i)[live_eq::ARG.len()..])
                        .ok_or("Invalid live EQ session")
                })
                .transpose()?;
            let mut eq = None;
            if let Some(i) = arguments
                .iter()
                .position(|a| a.starts_with(hifi_curve::eq::ARG))
            {
                let arg = arguments.remove(i);
                let values = &arg[hifi_curve::eq::ARG.len()..];
                hifi_curve::eq::parse(values)?;
                eq = Some(values.to_owned());
            }
            let (mode, high, adaptive, film) = run_options(&mut arguments)?;
            if matches!(mode, Profile::Reference | Profile::AirOnly) && eq.is_some() {
                return Err("This selection does not accept EQ".into());
            }
            let mut host = host::Host::acquire(mode, high, adaptive, film)?;
            if let Some(id) = session {
                host.enable_live_eq(id, eq.as_deref())?;
            } else {
                host.eq = eq;
            }
            graph::observe(Some(host))?;
            Ok(())
        }
        Some("on") => service::start(tail),
        Some("off") if tail.is_empty() => service::stop(),
        _ => Err("unknown command. See --help".into()),
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hifi-curve: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries_cover_classic_and_suppress_stale_activity_while_held() {
        let mut output = serde_json::json!({
            "classic_meter":true,
            "air_status":{"state":"extending","activity_percent":62,"ceiling_hz":18000,"addition_db":-37.4}
        });
        let active = air_summary(&output).unwrap();
        for part in ["Classic", "62%", "-37.4 dB"] {
            assert!(active.contains(part));
        }
        output["air_hold"] = "mixed".into();
        assert_eq!(air_summary(&output).unwrap(), "Air (Classic)  held (mixed)");
        output["classic_meter"] = false.into();
        assert!(air_summary(&output).is_none());
        output["adaptive"] = true.into();
        assert_eq!(air_summary(&output).unwrap(), "Air+ (Air 2)  held (mixed)");
        output["film"] = true.into();
        assert_eq!(air_summary(&output).unwrap(), "Film  held (mixed)");
    }

    #[test]
    fn film_requires_a_deliberate_transient_choice() {
        let args = |s: &str| s.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        for bad in [
            "--film",
            "eq --film",
            "auto --film",
            "eq-air --film --adaptive",
            "air-only --film --film",
        ] {
            assert!(run_options(&mut args(bad)).is_err());
        }
        assert!(options(&args("eq-air --film")).is_err());
        if cfg!(feature = "neural") {
            assert_eq!(
                run_options(&mut args("auto")).unwrap(),
                (Profile::EqAir, true, true, false)
            );
            assert_eq!(
                run_options(&mut args("air-only --film")).unwrap(),
                (Profile::AirOnly, false, true, true)
            );
            assert_eq!(
                run_options(&mut args("--film --high-rate eq-air")).unwrap(),
                (Profile::EqAir, true, true, true)
            );
        } else {
            assert!(run_options(&mut args("eq-air --film")).is_err());
        }
    }

    #[test]
    fn adaptive_is_explicit_and_independent_of_clock_requests() {
        let parse =
            |args: &[&str]| options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap(), (Profile::Eq, false, false));
        for bad in [
            &["eq", "--adaptive"][..],
            &["--adaptive"],
            &["air", "--adaptive"],
            &["auto", "eq"],
            &["air-only", "--adaptive", "--adaptive"],
        ] {
            assert!(parse(bad).is_err());
        }
        if cfg!(feature = "neural") {
            assert_eq!(parse(&["auto"]).unwrap(), (Profile::EqAir, true, true));
            assert_eq!(
                parse(&["air-only", "--adaptive"]).unwrap(),
                (Profile::AirOnly, false, true)
            );
            assert_eq!(
                parse(&["--adaptive", "--high-rate", "eq-air"]).unwrap(),
                (Profile::EqAir, true, true)
            );
        } else {
            assert!(parse(&["auto"]).is_err());
        }
    }

    #[test]
    fn defaults_are_local_and_synthesis_is_explicit() {
        let parse =
            |args: &[&str]| settings(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap(), (Profile::Eq, false));
        assert_eq!(
            parse(&["--high-rate", "reference"]).unwrap(),
            (Profile::Reference, true)
        );
        assert_eq!(parse(&["air"]).is_ok(), cfg!(feature = "neural"));
        for mode in ["air-only", "eq-air"] {
            assert_eq!(
                parse(&[mode, "--high-rate"]).is_ok(),
                cfg!(feature = "neural")
            );
        }
        for args in [
            &["game", "--high-rate"][..],
            &["air", "--high-rate"],
            &["game", "balanced"],
            &["--high-rate", "--high-rate"],
            &["bypass"],
            &["unknown"],
        ] {
            assert!(parse(args).is_err(), "unexpected valid option {args:?}");
        }
    }
}
