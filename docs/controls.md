# Session controls

Otofex includes a local dashboard, a command line and an optional Noctalia panel. They use the same installed engine. To keep upgrades from Hi-Fi Curve working, the archive prefix, executable names, `hifi-curve.service`, configuration paths and Noctalia ID `rexllz/hifi-curve` stay the same. Start by closing any foreground `hifi-curve run`. Keep the physical output selected.

## Install

Use Linux with PipeWire, WirePlumber 0.5 or newer including `wpctl`, systemd user services and `xdg-open`. Set a local graphical browser as the HTML file handler. The dashboard uses a private `XDG_RUNTIME_DIR` for its [one-time launch page](../SECURITY.md). The panel targets Noctalia 5.8, plugin API 60. The Web UI works without Noctalia or Niri.

### Prebuilt bundle

The prebuilt bundle targets x86-64 Linux with glibc 2.43 or newer. Check with `uname -m` and `getconf GNU_LIBC_VERSION`. Use the source build for other systems. Review the release and installer before running it. This installs files for your user only and leaves login startup unchanged.

Run in a fresh directory. This checks the archive against the published checksum before extracting it.

```sh
(
set -eu
url=https://github.com/rexllz/otofex/releases/download/v0.4.2
file=hifi-curve-0.4.2-linux-x86_64.tar.gz
curl -fLO "$url/$file"
curl -fLO "$url/SHA256SUMS"
grep "  $file$" SHA256SUMS | sha256sum -c -
tar -xzf "$file"
cd hifi-curve-0.4.2-linux-x86_64
./install.sh --prebuilt
~/.local/bin/hifi-control web
)
```

If the Noctalia panel is already installed, use `./install.sh --prebuilt --noctalia` in the extracted directory to update it too. See [restarting active sessions](#source-and-upgrades) before reopening the dashboard. For the volume shortcut use `./install.sh --prebuilt --bind-volume` in that directory. The checksum verifies file integrity against this release. It is unsigned.

### Source and upgrades

Use the [build prerequisites](../README.md#build-from-source). Choose one installer invocation from the checkout.

| Command | Result |
| --- | --- |
| `./install.sh` | Engine, DSP library, user service and dashboard |
| `./install.sh --control-only` | Only the dashboard and control command for the matching 0.4 engine in `~/.local/bin` |
| `./install.sh --noctalia` | Standard install plus the enabled panel |
| `./install.sh --bind-volume` | Standard install, enabled panel and middle-click action |
| `./install.sh --noctalia-files` | Standard install and panel files, with enablement left to your desktop configuration |

Combine `--control-only` with a panel option to keep an existing engine. Source builds also accept `--without-neural`. Selecting Air then returns an error before stopping a running filter. Installation leaves playback and login startup unchanged. Close existing dashboards and reopen them after updating. A running filter still has its old code until restarted. If the dashboard preview is running, use `~/.local/bin/hifi-control reload` while playback is paused. It reopens the same session settings with the installed binaries. A failed start triggers a second attempt with the prior settings. Keep the previous install if you may need to restore its binaries.

For a running login service, use `systemctl --user restart hifi-curve.service` instead. A foreground session can be stopped with Ctrl+C and started again with the same command. Skip these steps when processing is already off.

### Foreground playback

From the source checkout, run the following as your normal user. Start a stereo stream, keep your physical output selected and use Ctrl+C to end the trial.

```sh
cargo build --locked --release --workspace --features neural --lib --bins
./target/release/hifi-curve run auto
```

In another terminal, use `./target/release/hifi-curve status`. Select `run eq` for EQ alone or `run air-only --adaptive` to hear Air 2 without EQ. For a separate rate preference, append `--high-rate` to either choice.

### Start on login

Only use these commands if you want persistent processing. End the dashboard session using `~/.local/bin/hifi-control off`, then run `~/.local/bin/hifi-curve on eq-air --adaptive`. This enables the user service and restarts playback. Run `~/.local/bin/hifi-curve off` to stop it and disable startup.

## Web UI

Run `~/.local/bin/hifi-control web`. The header in both the dashboard and the Noctalia panel shows the version of `hifi-control`. Use `~/.local/bin/hifi-curve --version` to check the installed engine. Choose **Air**, **Air+** or **Film**. Click the highlighted mode again to turn off treble enhancement. EQ stays as you set it. With EQ off and no mode selected, playback is direct.

| Button | Processing | Delay at 48 kHz |
| --- | --- | ---: |
| Air | Classic model | 5 ms |
| Air+ | Air 2 adaptive model, with cutoff detection | 5 ms |
| Film | Air 2 plus a second model with more context | 90.33 ms |

The [0.4.0 binary bundle](https://github.com/rexllz/otofex/releases/tag/v0.4.0) has the earlier layout. Enable its Air switch and select **Classic**, **Air 2** or **Film** respectively. Upgrade the engine, dashboard and any installed panel together for the single row of buttons in 0.4.2.

With high rates off, Classic runs only at 48 kHz and Air+ follows all six supported clocks. Unsupported Air clocks keep EQ if selected. The screenshots here use sample readings for illustration. The buttons show the request. **Current path** and **DSP delay** show the running route. An ≈ marks an estimate. The dashboard refreshes every two seconds while visible. Effects cover eligible stereo devices. Changes can briefly interrupt playback.

Enable **High rates** while EQ or Air is active to suggest a higher graph rate for capable wired devices. This also allows [CPU Air processing](design.md#multirate-air) at 44.1, 88.2, 96, 176.4 and 192 kHz. A Bluetooth link retains its negotiated transport. The preference follows effect toggles and preset edits until both effects are off. Selecting an exact CLI mode replaces the preference. The legacy `air` mode keeps its original behavior. Upgrade both the engine and controls before using multirate Air.

When no mode is selected, the dashboard's **Auto setup** enables EQ, [Air+](adaptive.md) and high rates. It keeps the session's EQ choice. **Use auto** under Equalizer clears a manual curve. The CLI command `air-on` remembers Classic or regular Air 2 for this login in `$XDG_RUNTIME_DIR/hifi-control.air` and initially selects Air+. The explicit `air-only` and `eq-air` commands select Classic for compatibility.

Every current Air renderer shows an activity bar and a synthesis ceiling. Air 2 and Film can also estimate a spectral edge. Classic reports its gate activity without estimating a cutoff. The ceiling describes the highest band the processor can add on this route. The percentage shows how often synthesis ran over roughly 200 ms. Neither value measures hearing, quality or volume. Regular Air 2 updates every 2.5 ms. Film evaluates a second stage roughly every 10.7 ms and reports the surviving edits on the delayed output. The panels sample status periodically.

**How much is Air adding?** Hover over the bar, open the panel or look below the activity bar in the dashboard. In the illustrated example, Air ran for 73% of the recent analysis steps, yet its added signal was 54 dB below the original. That is about one five-hundredth of the original's RMS amplitude. Nothing turned the track down by 54 dB. The level describes the extra sound only, measured before EQ. It cannot predict how much you will like the result.

The [meter](adaptive.md#reading-the-live-status) needs 200 ms of aligned output on a verified single-source route. A gap of a few milliseconds in processing no longer hides the Air badge when recent activity and a measured edit agree. An invalid route, another player or a call clears the reading. If the signal is too quiet or no measurable addition is present, the level can be blank. Switching EQ alone does not change this measurement.

![Classic active on a single 48 kHz stream with EQ](control-classic.png)

**Film is a listening trial.** Its second model can soften, omit or strengthen an Air 2 addition. Select it only if you can accept **90–94 ms of DSP buffering in every filtered app**, even when the model is waiting or several streams are playing. A movie player may compensate. Check speech against the picture. Use **Air+** for interactive playback or if speech lags. The [listening room](https://rexllz.github.io/otofex/listening-room.html?compare=film) aligns the alternatives for a listening test. It cannot demonstrate lip sync.

EQ edits, rate changes, Retry and Reload preserve Film. Turning Air off, selecting Auto setup or starting a new login clears the trial. Closing a panel leaves the session running. Film has no login-service option.

![Example dashboard with Air+ and Warm selected on a stereo output](control.png)

The controls run a transient user service. A profile change stops any active installed Otofex service for this session. Clearing the selected mode and disabling EQ stops processing and leaves login settings intact. Closing the dashboard leaves processing active. After three minutes without an authenticated request the dashboard server exits. Reopen it with the command above. To return to the saved login service, run `hifi-control off` then `systemctl --user start hifi-curve.service`. Use `hifi-curve on` only if you also want to enable autostart.

When a foreground command such as `hifi-curve run eq --high-rate --eq=1.5,0.75,0,-0.5,-0.5` owns the filters, both UIs show its settings and lock effect changes. The demo and output volume remain available. Stop the foreground process with Ctrl+C to edit the session. New workers also publish the current EQ choice on the live bar tooltip. A worker from a prior build can lack these fields. Stop it and start the new build once.

## Audition a preset

Expand **Demo** in either panel, then press **Play original** or **Play 10 kHz cut**. Opening and closing the controls leaves playback alone. Both control one local music stream through PipeWire's `pw-play`. Each press starts from zero, including repeated presses of the same button. The [CC0 stereo excerpt](../control/assets/README.md) plays four times (about 37 seconds total). **Stop** ends just that stream. Closing the panel or disabling EQ leaves it playing until it finishes. Use Bluetooth stereo for comparisons. Headset call routes can play the sample without any effects.

Both variants use the same 48 kHz stereo format and duration. A symmetric 97-tap filter reduces content above 10 kHz in the second one. Both play through your current effects. To isolate synthesis, disable EQ, keep the output volume fixed and replay the cut version after each change. The original can serve as a reference with both effects off.

In Noctalia the arrows immediately apply the previous or next preset, enable EQ and keep Air unchanged. The Web UI lets you preview a curve before applying. A clean recording may not trigger audible Air synthesis.

For a continuous comparison, enable EQ once, then switch between **Flat** and a preset while the same passage plays. In a current dashboard session, the Web UI says **Presets blend without reconnecting.** Manual bands and **Use auto** use the same 20 ms transition. The audio keeps moving through the filter at its existing delay. Flat leaves Air intact. To compare with direct playback, turn both effects off.

Changing effects, renderer or rate preference, reloading or retrying can briefly interrupt playback. An older engine, an existing login service or a manual value that cannot be represented in steps of 0.0025 dB can also require a reconnect. If the EQ readout becomes unknown, check the session and retry before assuming a preset took effect.

To check the demo on a private virtual output, build the whole workspace with `cargo build --locked --release --workspace --lib --bins --example session --features neural` and run `target/release/examples/session --demo`. Add `--adaptive` to verify that the filter detects the controlled cut while both PCM rates remain 48 kHz.

## Session equalizer

The solid green line shows the EQ on the current playback path. Selecting a different preset or moving a slider adds a dashed amber preview. You can compare both curves before applying the change. On a direct, idle or unconfirmed path, only the dashed preview appears. The chart clears when the panel loses contact with the controller. The curves describe the equalizer alone.

![Applied Warm curve in green and an uncommitted Vocal preset in amber on a virtual Bluetooth output](eq-preview.png)

Select one of eight presets or drag the sliders and press **Apply EQ** (or **Enable EQ**). Applying enables EQ and keeps Air as selected. **Use auto** enables EQ and clears the manual override. Each eligible output uses its own [offline AutoEq match](../data/README.md) or Default. The panel shows AutoEQ only for a matched filter. Bluetooth call mode bypasses both effects. The last applied weights are remembered in `$XDG_RUNTIME_DIR/hifi-control.eq` for this login, even across direct playback. The chart shows only the fixed EQ. Its center frequencies, Q and reference gains come from the same Rust constants as the playback engine. The displayed peak is the largest boost sampled along that response curve. An actual track can still clip at a different frequency or with less boost.

Neither effect applies a full-band volume envelope, fixed trim or lookahead limiter. Adaptive Air controls the level of its own synthetic addition. A stereo sample pair above full scale is scaled together for that frame only. This can distort loud peaks and leaves intersample overs possible. Reduce boosts if needed. The presets are listening preferences without device-specific calibration.

**Default** uses a mild curve of +0.50, −0.75, +1.00, 0 and +0.50 dB. **Flat** sets every band to 0 dB and overrides device matching. Turning EQ off skips the EQ stage. With EQ and Air both off the graph returns to ordinary direct playback.

The five weights are in dB at 130, 350, 2300, 5000 and 10000 Hz. Each accepts −4 to +4. The bands overlap, so actual response can exceed an individual weight. Examples for one session follow.

```sh
hifi-control eq/1.5,0.5,0,-0.5,0
hifi-control eq/default
hifi-control off
hifi-curve run eq-air --eq=0,-0.5,1,0,0
```

Run `hifi-control eq-on/default` to restore automatic selection and keep the Air mode unchanged. The five-band approximation cannot reproduce a full parametric correction. Avoid stacking corrections.

## Noctalia and Niri

Run the panel installer while Noctalia is running. The optional middle-click action preserves the default left-click audio panel, right-click mute and wheel volume. An existing middle-click assignment or a conflicting file is preserved. If you manage your own config, use `--noctalia` and merge this line into the existing actions table.

```toml
[widget.volume.actions]
middle = "panel-toggle rexllz/hifi-curve:panel"
```

Open the panel without a mouse using `noctalia msg panel-toggle rexllz/hifi-curve:panel`. During playback the device row ends with the actual output rate, such as **48 kHz**, and the line below adds the filter rate and DSP delay. The next line pairs the player's rate and sample format with the output format. When playback stops, the row changes to **Idle**. The rate disappears once PipeWire suspends the device, because a suspended device has none.

Panels from 0.4.1 and earlier show the output rate only in the line below the name. Run the installer with `--noctalia` to update one.

![Bar badge and open Noctalia panel with the device, its output rate, the three modes, EQ, High rates, Demo and volume](panel.png)

Pick one mode or click the selected one to clear it. The arrows next to EQ change presets. The panel can also toggle system mute and launch the Web UI. The [panel source](../noctalia/hifi-curve/) calls the controller by its installed path.

In Niri you can open the dashboard directly. Add the shortcut inside your existing `binds` block, picking an unused key combination. Validate your changes with `niri validate`.

```kdl
binds {
    Mod+Shift+H { spawn "sh" "-c" "exec ~/.local/bin/hifi-control web"; }
}
```

## Read the top bar at a glance

The badge beside the volume in [the picture above](#noctalia-and-niri) is the bar text described here. Click it to open the panel or right-click it to open the dashboard.

All three displays use one Rust implementation. The mode buttons and switches show what you selected for the session. The label says what the default output is doing now. Other active outputs appear separately by their temporary PipeWire ID in the tooltip, panel and dashboard. A pinned player can keep playing on a second device while the default is idle. A superscript ⁺ on the bar means another output or a direct stream is active too.

| Bar text | Meaning |
| --- | --- |
| `EQ+Film` or `Film` | The optional second stage is contributing to this stream. |
| `EQ+A2` or `A2` | Air+ (Air 2) is adding high frequencies to this stereo stream. |
| `EQ` | The equalizer is active. Air may be waiting for evidence, a complete route or a single source. |
| `Dry` | The filter retains its delay but is adding no treble or EQ. |
| `Direct` | Playback bypasses this filter. Call and unsupported output layouts stay direct. |
| `A1` or `EQ+A1` | Air (Classic) is adding high frequencies on a verified stereo route. Older workers must restart before they can report activity. |
| `!` at the end | [Peak guard](peak-guard.png) acted on a recent stereo frame. Check the tooltip for the affected output. |
| `Idle` or `?` | No active playback or insufficient routing information. |

If **!** appears often, try **Flat** or reduce positive bands one at a time. Lowering the player's signal before it enters the filter can also help. Turning down an amplifier after the filter cannot undo digital overload. The warning disappears after four seconds of audio without another event. Stopping a stream or changing the route clears the live warning. The curve preview predicts EQ boost and the warning reports an actual event. Neither measures clipping that happened inside the recording or later at the DAC.

Running `hifi-control bar` prints one JSON object with a short label and tooltip. For a Noctalia installation with the optional `tordex/stdout` plugin, add the following widget to your configuration and include `"hifi-status"` beside `"volume"` in the appropriate bar group. The normal volume shortcut and Web UI work without this widget.

```toml
[widget.hifi-status]
type = "tordex/stdout:bar"
cmd = "$HOME/.local/bin/hifi-control bar"
interval = 2
interval_units = "1"
json = true

[widget.hifi-status.actions]
left = "panel-toggle rexllz/hifi-curve:panel"
right = "exec $HOME/.local/bin/hifi-control web"
```

Input PCM describes the rates exposed by the players. DSP and Out refer to the filter clock and the device's negotiated PCM rate. Hover the badge to see the attached filter’s settings even when idle. During playback the tooltip also shows input rates and the same verified cutoff, synthesis ceiling and activity summary as the panel and Web UI. Activity averages about 200 ms. It may remain above zero just after the current path has switched from synthesis back to EQ or dry.

Expand **In … → Out …** in the Web UI to see what the negotiated formats mean. The same line is available in the panel and on hover. `S16LE · 2 ch` means little-endian signed 16-bit samples with two channels. `F32P` stores each channel separately as 32-bit floating point. These describe the live PipeWire nodes after decoding. A browser can convert a compressed file to float, and a device can use another format internally. Neither label establishes whether the file was lossless.

If more than one player is active, the controls pair the observed rates and formats instead of assigning the faster clock to every stream. Three distinct combinations fit on the line. The JSON keeps the full list. An explicit mono stream shows why Air is waiting. Unknown fields remain empty, and the format line clears when playback stops.

![Two players at different rates and formats, with EQ active and Film waiting](mixed-pcm.png)

The Web UI and panel refresh independently. A brief difference is possible between snapshots, especially during a transient or a device change. A disconnected control clears its live reading. A badge alone cannot measure fidelity.

If game audio crosses the Film buffer, the bar tooltip, panel and dashboard [show a delay reminder](film-game.png). Select **Air** or **Air+** to reduce the delay. This applies even when synthesis is waiting and the badge says **EQ** or **Dry**. Some games omit this tag. The controls leave the choice to you because changing the filter during a game can briefly interrupt other players too.

### When Bluetooth sounds like a phone call

Open the panel or hover over the badge. The dashboard, panel and tooltip identify the Bluetooth transport and show its codec when available. A player can send 48 kHz stereo while a headset uses 16 kHz for a call. Check the output and profile together. A low-rate music file playing over a stereo connection is a different case. For a call profile, Otofex leaves playback direct, even if you selected EQ and Air for your session. After a call, select the stereo profile in your system sound settings if it did not return. The app leaves the microphone and profile selection alone.

![Virtual call profile with 48 kHz player PCM, 16 kHz output and MSBC](bluetooth-call.png)

### When the output changes

The device name, main path and volume follow the default output. Other active outputs appear separately in the dashboard, panel and bar tooltip. For example, a browser on the default headphones can be using Film while a player pinned to another output gets EQ alone. When the browser pauses, the default shows idle and the other output remains visible until playback there ends.

![Idle default headphones and an active EQ and Air+ stream on a second output](other-output.png)

The Web UI remembers which output you pressed Mute on or started dragging the volume slider on. The desktop controls compare both the PipeWire node number and its per-session object serial. A stale volume or mute command is rejected if the default changed. Wait for the current device and try again. The dashboard clears an unfinished EQ draft when the output changes.

When a playback stream identifies itself as a virtual mixer or part of a linked processing chain, Air waits. The original signal continues through the selected EQ or the dry path. You can leave Air on for the next ordinary player. This applies to Classic, Air 2 and Film.

If either stereo pair is missing or has the left and right channels crossed, the controls show a link problem. A mono player may feed both sides from one port. Losing one side still triggers a check. If a patch bay sends the **same** player to the output both directly and through the filter, the two copies can echo or sound hollow. The bar and web panel warn about the duplicate immediately on the next reading. Two separate players can still share an output. A direct feedback link into the filter triggers immediate withdrawal.

If a stereo or duplicate link error persists for 400 ms, the controller withdraws that filter. Unknown channel positions alone hold Air and still allow EQ. If a service is running and an eligible default output has no filter, **Retry session** starts a new preview with the same effects, curve and rate preference. When the default is an eligible output, the controller checks its node, serial, profile and selected Air renderer. A second device attaching first cannot confirm a successful retry. This manual restart can briefly interrupt other outputs. It leaves login settings untouched. A call, an unknown source format or an unsupported layout does not require a retry.

## Command reference

| `hifi-control` argument | Action |
| --- | --- |
| `status` | JSON with requested settings, volume, mute, current `playback` and `other_outputs` |
| `bar` | One JSON badge for the active route |
| `reload` | Reopen a running dashboard preview after an upgrade with the same effects, curve and rate preference |
| `retry` | Reopen the current session if the default eligible output is missing its filter |
| `web` | Open a local dashboard |
| `auto` | Select EQ, Adaptive Air and high rates for this session |
| `air-classic`, `air-plus`, `air-film` | Select Air, Air+ or Film directly while keeping EQ and the rate preference. Use `air-off` to clear the selection. |
| `adaptive-on`, `adaptive-off` | Choose regular Air 2 or Classic while Air is on |
| `film-on`, `film-off` | With Air enabled, start the longer trial or return from Film to regular Air 2 |
| `demo-play`, `demo-limited`, `demo-stop` | Restart original, restart the 10 kHz cut, or stop the demo |
| `preset-prev`, `preset-next` | Apply the adjacent preset and enable EQ |
| `eq-on`, `eq-off`, `air-on`, `air-off` | Change one effect and keep the other |
| `eq`, `air-only`, `eq-air` | Select an exact combination |
| `high-on`, `high-off` | Change the rate preference while keeping the selected EQ and Air mode |
| `eq-high`, `air-only-high`, `eq-air-high` | Select effects and request up to 192 kHz on wired outputs |
| `off` | Stop the preview or active user service for this session, including during a PipeWire outage. The result can show `unavailable` until audio returns. |
| `mute`, `volume/35` | Toggle mute or set the default output to 35%. Range 0–100 |
| `--version`, `--help` | Check installation and usage |

Volume and mute affect the real system output. Lower the listening level before switching. For route diagnostics across all outputs run `hifi-curve status --json`.

## Remove the integration

1. Stop the session with `~/.local/bin/hifi-control off` and close the dashboard.
2. If installed, disable the panel with `noctalia msg plugins disable rexllz/hifi-curve`. Remove only the installer-created `hifi-curve.toml` in the Noctalia config directory or the action you added by hand. Remove the `hifi-curve` plugin directory under the Noctalia data directory. Defaults are `~/.config/noctalia` and `~/.local/share/noctalia/plugins/hifi-curve`. Run `noctalia msg config-reload`.
3. Remove `~/.local/bin/hifi-control`. The engine can stay installed.
4. For a full uninstall, first run `~/.local/bin/hifi-curve off`. Remove `~/.local/bin/hifi-curve`, `~/.local/lib/hifi-curve/libhifi_curve.so` and `~/.config/systemd/user/hifi-curve.service`. Run `systemctl --user daemon-reload`. To forget saved profiles, remove just `service-v4.conf` and `service.conf` in `~/.config/hifi-curve/` if present. If you set `XDG_CONFIG_HOME`, use it in place of `~/.config`.
