//! Sustained mixed-client playback and graph error counts. Use with --soak.
use crate::{Result, Rig, Task, check_mix, ensure, wait_for};
use std::{
    collections::BTreeMap,
    fs,
    process::Stdio,
    thread::sleep,
    time::{Duration, Instant},
};

pub fn run(rig: &Rig, seconds: u32, mode: &str, web: bool) -> Result<()> {
    ensure((5..=1200).contains(&seconds), "choose 5 to 1200 seconds")?;
    let _engine = rig.run(mode, false)?;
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
    check_mix(rig, web)?;
    ensure(maxima.values().all(|n| *n == 0), "profiler reported errors")
}
