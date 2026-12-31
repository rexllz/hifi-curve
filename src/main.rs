mod autoeq;
mod format;
mod graph;
mod host;
use hifi_curve::Profile;
use std::{
    env,
    process::{Command, ExitCode},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "Hi-Fi Curve — stereo playback on PipeWire + WirePlumber

  hifi-curve --autoeq-license             Show the embedded AutoEq notice
  hifi-curve status [--json]              Inspect actual routing and PCM rates
  hifi-curve run [PROFILE] [--high-rate] [--eq=dB,dB,dB,dB,dB]  Run until Ctrl+C, with no saved changes
  hifi-curve on [PROFILE] [--high-rate]   Enable the installed user service
  hifi-curve off                          Stop it and disable autostart

Effects
  eq          Automatic device match or mild five-band EQ (default)
  air-only    Neural high-band synthesis at 48 kHz, bypass at other rates
  eq-air      Air followed by EQ, EQ alone at other rates

The optional run EQ sets 130, 350, 2300, 5000 and 10000 Hz (-4 to +4 dB).
Legacy profiles remain available for old service files.

High-rate mode suggests up to 192 kHz on capable wired devices. The graph
makes the final choice. Normal mode follows the graph's negotiated rate.";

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
    if high && (profile.uses_air() || profile == Profile::Game) {
        return Err("--high-rate can be combined with eq".into());
    }
    Ok((profile, high))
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
            "Output {}  {state}  {rate}  {mode}{fallback}{source}{filter}{delay}  |  {preference}\n  {} stream(s) into filter, {} active return channel(s), {} direct stream(s)",
            node["id"],
            node["streams_into_filter"],
            node["active_filter_channels"],
            node["direct_streams"]
        );
    }
    Ok(())
}

fn systemctl(args: &[&str]) -> Result<()> {
    if !Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()?
        .success()
    {
        return Err("user service operation failed".into());
    }
    Ok(())
}

fn service(start: bool, args: &[String]) -> Result<()> {
    let (profile, high) = settings(args)?;
    if start && !args.is_empty() {
        let dir = env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join(".config")))
            .ok_or("no user configuration directory")?
            .join("hifi-curve");
        std::fs::create_dir_all(&dir)?;
        let temp = tempfile::NamedTempFile::new_in(&dir)?;
        std::fs::write(
            temp.path(),
            format!(
                "HIFI_CURVE_OPTIONS={}{}\n",
                profile.name(),
                if high { " --high-rate" } else { "" }
            ),
        )?;
        temp.persist(dir.join("service.conf"))?;
    }
    if start {
        systemctl(&["enable", "hifi-curve.service"])?;
        systemctl(&["restart", "hifi-curve.service"])
    } else {
        systemctl(&["disable", "--now", "hifi-curve.service"])
    }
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
                "Hi-Fi Curve {} (neural: {})",
                env!("CARGO_PKG_VERSION"),
                cfg!(feature = "neural")
            );
            Ok(())
        }
        Some("status") if tail.is_empty() || tail == ["--json"] => status(!tail.is_empty()),
        Some("run") => {
            let mut options = tail.to_vec();
            let mut eq = None;
            if let Some(i) = options
                .iter()
                .position(|a| a.starts_with(hifi_curve::eq::ARG))
            {
                let arg = options.remove(i);
                let values = &arg[hifi_curve::eq::ARG.len()..];
                hifi_curve::eq::parse(values)?;
                eq = Some(values.to_owned());
            }
            let (mode, high) = settings(&options)?;
            if matches!(mode, Profile::Reference | Profile::AirOnly) && eq.is_some() {
                return Err("This selection does not accept EQ".into());
            }
            let mut host = host::Host::acquire(mode, high)?;
            host.eq = eq;
            graph::observe(Some(host))?;
            Ok(())
        }
        Some("on") => service(true, tail),
        Some("off") if tail.is_empty() => service(false, tail),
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
    fn defaults_are_local_and_synthesis_is_explicit() {
        let parse =
            |args: &[&str]| settings(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap(), (Profile::Eq, false));
        assert_eq!(
            parse(&["--high-rate", "reference"]).unwrap(),
            (Profile::Reference, true)
        );
        assert_eq!(parse(&["air"]).is_ok(), cfg!(feature = "neural"));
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
