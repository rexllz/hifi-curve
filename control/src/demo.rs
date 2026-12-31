//! One finite, local stereo stream shared by the dashboard and Noctalia.
use super::{Result, active, run};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

const UNIT: &str = "hifi-curve-demo.service";
// ADnova, minifunk (CC0). See control/assets/README.md for the source and edits.
const CLIP: &[u8] = include_bytes!("../assets/minifunk.pcm");
const REPEATS: usize = 4;

pub fn playing() -> bool {
    active(UNIT)
}

pub fn set(play: bool) -> Result<()> {
    if play == playing() {
        return Ok(());
    }
    if !play {
        run("systemctl", &["--user", "stop", UNIT])?;
        return Ok(());
    }
    run(
        "systemd-run",
        &[
            "--user",
            "--quiet",
            "--collect",
            "--service-type=exec",
            &format!("--unit={UNIT}"),
            // Bound the session even if an output disappears mid-clip.
            "--property=RuntimeMaxSec=50s",
            env::current_exe()?
                .to_str()
                .ok_or("Invalid executable path")?,
            "demo-worker",
        ],
    )?;
    sleep(Duration::from_millis(150));
    if !playing() {
        return Err("Could not start the demo. Check pw-play and the default output.".into());
    }
    Ok(())
}

pub fn worker() -> Result<()> {
    // Use the ordinary music route. Never bind directly to a hardware sink.
    let mut child = Command::new("pw-play")
        .args([
            "--raw",
            "--rate=48000",
            "--channels=2",
            "--format=s16",
            "--media-role=Music",
            "-",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().ok_or("Missing audio pipe")?;
    let result = (0..REPEATS).try_for_each(|_| pipe.write_all(CLIP));
    drop(pipe);
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err("Demo playback failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clip_has_stereo_content_and_quiet_loop_edges() {
        assert_eq!(CLIP.len(), 443077 * 4);
        let samples = CLIP
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes(*s))
            .collect::<Vec<_>>();
        assert!(samples.as_chunks::<2>().0.iter().any(|p| p[0] != p[1]));
        assert!(samples.iter().any(|v| v.unsigned_abs() > 8000));
        assert!(samples.iter().all(|v| v.unsigned_abs() < 17000));
        assert!(
            samples[..2]
                .iter()
                .chain(samples.iter().rev().take(2))
                .all(|v| v.unsigned_abs() < 4)
        );
    }
}
