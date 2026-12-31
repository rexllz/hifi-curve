# Session controls

The development build ships a Rust controller, a browser dashboard and an optional Noctalia panel. They use the same installed engine. Start by closing any foreground `hifi-curve run`. Keep the physical output selected.

## Install

Use Linux with PipeWire, WirePlumber including `wpctl`, systemd user services and `xdg-open`. The dashboard needs a local graphical browser. The panel targets Noctalia 5.8, plugin API 60. The Web UI works without Noctalia or Niri.

### Prebuilt bundle

The 0.3 binary has the original profile selector. Build from current source for independent switches. The 0.3 binary targets x86-64 Linux with glibc 2.43 or newer. Check with `uname -m` and `getconf GNU_LIBC_VERSION`. Use the source build for other systems. Review the release and installer before running it. From a new download directory, run the following commands.

```sh
set -e
url=https://github.com/rexllz/hifi-curve/releases/download/v0.3.0
file=hifi-curve-0.3.0-linux-x86_64.tar.gz
curl -fLO "$url/$file"
curl -fLO "$url/SHA256SUMS"
grep "  $file$" SHA256SUMS | sha256sum -c -
tar -xzf "$file"
cd hifi-curve-0.3.0-linux-x86_64
./install.sh --prebuilt
~/.local/bin/hifi-control web
```

For the volume shortcut use `./install.sh --prebuilt --bind-volume` in that directory. The checksum verifies file integrity against this release. It is unsigned.

### Source and upgrades

Use the [build prerequisites](../README.md#build-and-try). Choose one installer invocation from the checkout.

| Command | Result |
| --- | --- |
| `./install.sh` | Engine, DSP library, user service and dashboard |
| `./install.sh --control-only` | Only the dashboard and control command for the matching development engine in `~/.local/bin` |
| `./install.sh --noctalia` | Standard install plus the enabled panel |
| `./install.sh --bind-volume` | Standard install, enabled panel and middle-click action |
| `./install.sh --noctalia-files` | Standard install and panel files, with enablement left to your desktop configuration |

Combine `--control-only` with a panel option to keep an existing engine. Source builds also accept `--without-neural`. Selecting Air then returns an error before stopping a running filter. Installation leaves playback and login startup unchanged. Close existing dashboards and reopen them after updating.

## Web UI

Run `~/.local/bin/hifi-control web`. Switch EQ and Air independently. Both off removes the session filter. Air adds 240 frames at 48 kHz. At any other graph rate Air alone passes through unchanged, and EQ + Air keeps only EQ. The switches show the request. Active effects and delay show the running route. The dashboard refreshes every three seconds while visible. Effects cover eligible stereo devices. Changes can briefly interrupt playback.

![Session dashboard showing a stereo test signal](control.png)

The controls run a transient user service. A profile change stops any active installed Hi-Fi Curve service for this session. Turning both switches off stops processing and leaves login settings intact. Closing the dashboard leaves processing active. After three minutes without an authenticated request the dashboard server exits. Reopen it with the command above. To return to the saved login service, run `hifi-control off` then `systemctl --user start hifi-curve.service`. Use `hifi-curve on` only if you also want to enable autostart.

## Audition a preset

Press **Play demo** in either panel. Both control one local music stream through PipeWire's `pw-play`. The [CC0 stereo excerpt](../control/assets/README.md) plays four times (about 37 seconds total). **Stop demo** ends just that stream. Closing the panel or disabling EQ leaves it playing until it finishes. Use Bluetooth stereo for comparisons. Headset call routes can play the sample without any effects.

In Noctalia the arrows immediately apply the previous or next preset, enable EQ and keep Air unchanged. The Web UI lets you preview a curve before applying. Changes can cause a brief gap while the filter reconnects. A clean recording may not trigger audible Air synthesis.

To check the demo on a private virtual output, build the whole workspace with `cargo build --locked --release --workspace --lib --bins --example session --features neural` and run `target/release/examples/session --demo`.

## Session equalizer

Select one of eight presets or drag the sliders and press **Apply EQ** (or **Enable EQ**). Applying enables EQ and keeps Air as selected. **Use auto** enables EQ and clears the manual override. Each eligible output uses its own [offline AutoEq match](../data/README.md) or Default. The panel shows AutoEQ only for a matched filter. Bluetooth call mode bypasses both effects. The last applied weights are remembered in `$XDG_RUNTIME_DIR/hifi-control.eq` for this login, even across direct playback. The chart shows only the fixed EQ.

EQ and Air have no adaptive gain, fixed trim, lookahead or release. A stereo sample pair above full scale is scaled together for that frame only. This can distort loud peaks and leaves intersample overs possible. Reduce boosts if needed. The presets are listening preferences without device-specific calibration.

The five weights are in dB at 130, 350, 2300, 5000 and 10000 Hz. Each accepts −4 to +4. The bands overlap, so actual response can exceed an individual weight. Examples for one session follow.

```sh
hifi-control eq/1.5,0.5,0,-0.5,0
hifi-control eq/default
hifi-control off
hifi-curve run eq-air --eq=0,-0.5,1,0,0
```

Run `hifi-control eq-on/default` to restore automatic selection and keep the Air switch unchanged. The five-band approximation cannot reproduce a full parametric correction. Avoid stacking corrections.

## Noctalia and Niri

Run the panel installer while Noctalia is running. The optional middle-click action preserves the default left-click audio panel, right-click mute and wheel volume. An existing middle-click assignment or a conflicting file is preserved. If you manage your own config, use `--noctalia` and merge this line into the existing actions table.

```toml
[widget.volume.actions]
middle = "panel-toggle rexllz/hifi-curve:panel"
```

Open the panel without a mouse using `noctalia msg panel-toggle rexllz/hifi-curve:panel`. The panel shows the effective filter rate, output rate and DSP delay. It can switch EQ and Air independently, toggle system mute and launch the Web UI. The [panel source](../noctalia/hifi-curve/) calls the controller by its installed path.

In Niri you can open the dashboard directly. Add the shortcut inside your existing `binds` block, picking an unused key combination. Validate your changes with `niri validate`.

```kdl
binds {
    Mod+Shift+H { spawn "sh" "-c" "exec ~/.local/bin/hifi-control web"; }
}
```

## Command reference

| `hifi-control` argument | Action |
| --- | --- |
| `status` | JSON with selected profile, default device, volume, mute state and route |
| `web` | Open a local dashboard |
| `demo-play`, `demo-stop` | Start or stop the local listening demo |
| `preset-prev`, `preset-next` | Apply the adjacent preset and enable EQ |
| `eq-on`, `eq-off`, `air-on`, `air-off` | Change one effect and keep the other |
| `eq`, `air-only`, `eq-air` | Select an exact combination |
| `eq-high` | Request up to 192 kHz |
| `off` | Stop the preview or active user service for this session |
| `mute`, `volume/35` | Toggle mute or set the default output to 35%. Range 0–100 |
| `--version`, `--help` | Check installation and usage |

Volume and mute affect the real system output. Lower the listening level before switching. For route diagnostics across all outputs run `hifi-curve status --json`.

## Remove the integration

1. Stop the session with `~/.local/bin/hifi-control off` and close the dashboard.
2. If installed, disable the panel with `noctalia msg plugins disable rexllz/hifi-curve`. Remove only the installer-created `hifi-curve.toml` in the Noctalia config directory or the action you added by hand. Remove the `hifi-curve` plugin directory under the Noctalia data directory. Defaults are `~/.config/noctalia` and `~/.local/share/noctalia/plugins/hifi-curve`. Run `noctalia msg config-reload`.
3. Remove `~/.local/bin/hifi-control`. The engine can stay installed. See the [engine removal instructions](../README.md#install-for-one-user) for a full uninstall.
