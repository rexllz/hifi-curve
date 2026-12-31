//! Sustained mixed-client playback and graph error counts. Use with --soak.
use crate::{Result, Rig, Task, check_mix, ensure, wait_for};
#[path = "../../src/audition.rs"]
mod audition;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    process::Stdio,
    thread::sleep,
    time::{Duration, Instant},
};

pub fn run(rig: &Rig, seconds: u32, mode: &str, web: bool) -> Result<()> {
    ensure((5..=1200).contains(&seconds), "choose 5 to 1200 seconds")?;
    let mut engine = rig.run(mode, false)?;
    let _game = rig.game("pipewire")?;
    let _firefox = if web { Some(rig.web()?) } else { None };
    let clients = if web { 2 } else { 1 };
    wait_for("mixed playback", || {
        Ok(rig
            .status()?
            .iter()
            .any(|n| n["streams_into_filter"] == clients && n["active_filter_channels"] == 2))
    })?;
    check_mix(rig, web)?;
    profile(rig, seconds, mode, || Ok(()))?;
    check_mix(rig, web)?;
    engine.stop()
}

/// Drive actual synthesis throughout the soak. The conventional mixed-client
/// case above exercises the complementary hold path.
pub fn live(rig: &Rig, seconds: u32, high: bool) -> Result<()> {
    ensure(rig.adaptive, "use --adaptive --live-soak SECONDS")?;
    ensure((5..=1200).contains(&seconds), "choose 5 to 1200 seconds")?;
    let source: Vec<_> = include_bytes!("../../control/assets/minifunk.pcm")
        .as_chunks::<4>()
        .0
        .iter()
        .map(|frame| {
            std::array::from_fn(|c| {
                f32::from(i16::from_le_bytes([frame[2 * c], frame[2 * c + 1]])) / 32768.
            })
        })
        .collect();
    let pcm: Vec<_> = audition::limit_10k(&source)
        .into_iter()
        .flatten()
        .flat_map(f32::to_le_bytes)
        .collect();
    let mut engine = rig.run("eq-air", high)?;
    let mut player = Task(
        rig.cmd("pw-play")
            .args(["--raw", "--rate=48000", "--channels=2", "--format=f32", "-"])
            .stdin(Stdio::piped())
            .spawn()?,
    );
    let mut pipe = player.0.stdin.take().ok_or("no input pipe")?;
    let writer = std::thread::spawn(move || while pipe.write_all(&pcm).is_ok() {});
    let rate = if high { 192000 } else { 48000 };
    let expected = hifi_curve::Profile::EqAir.plan_for(rate, true, rig.film).1;
    let activity = || -> Result<Option<bool>> {
        let outputs = rig.status()?;
        Ok(outputs
            .iter()
            .find(|o| {
                o["filter_linked"] == true
                    && o["adaptive"] == true
                    && o["film"] == rig.film
                    && o["reported_delay_frames"] == expected
                    && o["algorithmic_delay_frames"] == expected
                    && o["active_filter_channels"] == 2
                    && o["streams_into_filter"] == 1
                    && o["direct_streams"] == 0
                    && o["filter_rate_hz"] == rate
                    && o["rate_hz"] == rate
                    && o["air_status"]["tracked_streams"] == 1
                    && o["air_status"]["source_hz"] == 48000
            })
            .map(|o| o["air_status"]["state"] == "extending"))
    };
    let mut adding = 0;
    let mut reads = 0;
    let result = (|| -> Result<()> {
        wait_for("active solo synthesis", || Ok(activity()? == Some(true)))?;
        profile(rig, seconds, "eq-air-live", || {
            let extended = activity()?.ok_or("lost the verified solo route")?;
            reads += 1;
            adding += usize::from(extended);
            Ok(())
        })?;
        println!("Verified snapshots={reads} adding={adding} rate_hz={rate}");
        ensure(adding > 0, "no active synthesis in live soak")
    })();
    drop(player);
    writer.join().map_err(|_| "demo writer panicked")?;
    engine.stop()?;
    result
}

fn profile(
    rig: &Rig,
    seconds: u32,
    mode: &str,
    mut check: impl FnMut() -> Result<()>,
) -> Result<()> {
    let output = rig.home.path().join("profiler.txt");
    let start = Instant::now();
    let mut top = Task(
        rig.cmd("pw-top")
            .args(["-b", "-n", &(seconds + 1).to_string()])
            .stdout(Stdio::from(fs::File::create(&output)?))
            .spawn()?,
    );
    while top.0.try_wait()?.is_none() {
        ensure(
            start.elapsed() < Duration::from_secs(u64::from(seconds) + 20),
            "profiler timeout",
        )?;
        check()?;
        sleep(Duration::from_secs(1));
    }
    let elapsed = start.elapsed().as_secs_f32();
    let mut maxima = BTreeMap::new();
    let mut active = 0;
    let mut rate = 0;
    let mut quantum = 0;
    let raw = fs::read_to_string(output)?;
    for line in raw.lines() {
        let cols: Vec<_> = line.split_ascii_whitespace().collect();
        if cols.len() < 10 || cols[0] != "R" {
            continue;
        }
        let name = cols.last().unwrap().to_string();
        let err: u32 = cols[8].parse()?;
        if name == "fixture.main" {
            active += 1;
            rate = cols[3].parse::<u32>()?;
            quantum = cols[2].parse::<u32>()?;
        }
        let entry = maxima.entry(name).or_insert(0);
        *entry = err.max(*entry);
    }
    println!(
        "profile={mode} elapsed_s={elapsed:.2} active_snapshots={active} rate_hz={rate} quantum={quantum} max_reported_errors={maxima:?}"
    );
    ensure(
        active >= seconds.saturating_sub(1),
        "missing active driver snapshots",
    )?;
    ensure(
        maxima
            .keys()
            .any(|name| name.starts_with("hifi-curve.out.")),
        "no active return path",
    )?;
    ensure(maxima.values().all(|n| *n == 0), "profiler reported errors")
}
