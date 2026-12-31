//! Use the installed command interface against an isolated graph. No settings
//! or services in the desktop session participate in this test.
use super::{Result, Rig, Task, ensure, wait_for};
use serde_json::Value;
use std::fs::File;

pub fn run(rig: &Rig) -> Result<()> {
    ensure(rig.adaptive, "use --adaptive --controls")?;
    let control = rig.bin.with_file_name("hifi-control");
    let read = |command: &str| -> Result<Value> {
        let output = rig.cmd(&control).arg(command).output()?;
        ensure(output.status.success(), "control command failed")?;
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let expect = |state: &str, text: &str| -> Result<()> {
        wait_for(state, || {
            let view = read("status")?;
            let bar = read("bar")?;
            Ok(view["playback"]["state"] == state && bar["class"] == state && bar["text"] == text)
        })
    };
    let mut filter = rig.run("eq-air", false)?;
    expect("idle", "Idle")?;
    let mut demo = Task(rig.cmd(&control).arg("demo-limited-worker").spawn()?);
    expect("extending", "EQ+A2")?;
    let talk = Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=s16",
                "--media-role=Communication",
                "-",
            ])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    expect("mixed", "EQ")?;
    demo.stop()?;
    expect("communication", "EQ")?;
    drop(talk);
    expect("idle", "Idle")?;
    let _demo = Task(rig.cmd(&control).arg("demo-limited-worker").spawn()?);
    expect("extending", "EQ+A2")?;
    filter.stop()?;
    expect("direct", "Direct")?;
    let _eq = rig.run("eq", false)?;
    expect("eq", "EQ")?;
    rig.add_output(
        "fixture.voice",
        90,
        "FL FR",
        "device.api=bluez5 api.bluez5.profile=headset-head-unit",
    )?;
    wait_for("voice output", || {
        Ok(rig.status()?.iter().any(|v| v["call"] == true))
    })?;
    let list = rig.status()?;
    let id = list
        .iter()
        .find(|v| v["call"] == true)
        .ok_or("missing voice output")?["id"]
        .to_string();
    rig.output("wpctl", &["set-default", &id])?;
    expect("call", "Direct")?;
    let view = read("status")?;
    ensure(
        view["playback"]["eq"] == false && view["playback"]["adding"] == false,
        "another output supplied a stale effect",
    )?;
    println!(
        "PASS  bar and dashboard agree on idle, synthesis, mixed, speech, direct, EQ and voice routes"
    );
    Ok(())
}
