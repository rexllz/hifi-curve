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

pub enum Action {
    Original,
    Limited,
    Stop,
}

pub fn set(clip: Action) -> Result<()> {
    // A second press must start at sample zero, even across control surfaces.
    let lock = std::fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(
            std::path::PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("No session")?)
                .join("hifi-control.demo.lock"),
        )?;
    lock.try_lock().map_err(|_| "Demo change in progress")?;
    if playing() {
        run("systemctl", &["--user", "stop", UNIT])?;
    }
    let worker = match clip {
        Action::Original => "demo-worker",
        Action::Limited => "demo-limited-worker",
        Action::Stop => return Ok(()),
    };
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
            worker,
        ],
    )?;
    sleep(Duration::from_millis(150));
    if !playing() {
        return Err("Could not start the demo. Check pw-play and the default output.".into());
    }
    Ok(())
}

// A controlled loss of bandwidth with exactly the same sample count, time
// origin and 48 kHz PCM format. Convolve once, outside the playback callback.
fn lowpass(samples: &[u8]) -> Vec<u8> {
    const HALF: usize = 48;
    let kernel: [f32; HALF + 1] = std::array::from_fn(|i| {
        if i == 0 {
            return 10_000. / 24_000.;
        }
        let t = std::f32::consts::PI * i as f32;
        let win = 0.5 + 0.5 * (t / HALF as f32).cos();
        win * (t * 10_000. / 24_000.).sin() / t
    });
    let dc = kernel[0] + 2. * kernel[1..].iter().sum::<f32>();
    let frames = samples.as_chunks::<4>().0;
    let mut x = vec![[0.; 2]; frames.len() + 2 * HALF];
    for (out, frame) in x[HALF..].iter_mut().zip(frames) {
        *out = std::array::from_fn(|c| {
            f32::from(i16::from_le_bytes([frame[2 * c], frame[2 * c + 1]]))
        });
    }
    let mut bytes = Vec::with_capacity(samples.len());
    for span in x.windows(2 * HALF + 1) {
        let mut y = span[HALF].map(|v| v * kernel[0]);
        for j in 1..=HALF {
            for c in 0..2 {
                y[c] += (span[HALF - j][c] + span[HALF + j][c]) * kernel[j];
            }
        }
        for v in y {
            bytes.extend_from_slice(&((v / dc).round() as i16).to_le_bytes());
        }
    }
    bytes
}

pub fn worker(limited: bool) -> Result<()> {
    let band_limited = limited.then(|| lowpass(CLIP));
    let audio = band_limited.as_deref().unwrap_or(CLIP);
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
    let result = (0..REPEATS).try_for_each(|_| pipe.write_all(audio));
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
    fn matched_demo_preserves_low_band_and_timing() {
        let src: Vec<_> = (0..4800)
            .flat_map(|i| {
                [800., 15000.].into_iter().flat_map(move |hz| {
                    let t = std::f64::consts::TAU * i as f64 / 48000.;
                    ((12000. * (t * hz).sin()).round() as i16).to_le_bytes()
                })
            })
            .collect();
        let dst = lowpass(&src);
        assert_eq!(dst.len(), src.len());
        for (a, b) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks::<4>().0)
            .skip(96)
            .take(4400)
        {
            let left = |v: &[u8; 4]| i16::from_le_bytes([v[0], v[1]]);
            assert!(left(a).abs_diff(left(b)) < 6);
            assert!(i16::from_le_bytes([b[2], b[3]]).unsigned_abs() < 6);
        }
    }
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
