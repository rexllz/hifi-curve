# Session controls

Hi-Fi Curve 0.3 ships a Rust controller, a browser dashboard and an optional Noctalia panel. They use the same installed engine. Start by closing any foreground `hifi-curve run`. Keep the physical output selected.

## Install

Use Linux with PipeWire, WirePlumber including `wpctl`, systemd user services and `xdg-open`. The dashboard needs a local graphical browser. The panel targets Noctalia 5.8, plugin API 60. The Web UI works without Noctalia or Niri.

### Prebuilt bundle

The 0.3 binary targets x86-64 Linux with glibc 2.43 or newer. Check with `uname -m` and `getconf GNU_LIBC_VERSION`. Use the source build for other systems. Review the release and installer before running it. From a new download directory, run the following commands.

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
| `./install.sh --control-only` | Only the dashboard and control command for an existing 0.2 or newer installation in `~/.local/bin` |
| `./install.sh --noctalia` | Standard install plus the enabled panel |
| `./install.sh --bind-volume` | Standard install, enabled panel and middle-click action |
| `./install.sh --noctalia-files` | Standard install and panel files, with enablement left to your desktop configuration |

Combine `--control-only` with a panel option to keep an existing engine. Source builds also accept `--without-neural`. Selecting Air then returns an error before stopping a running filter. Installation leaves playback and login startup unchanged. Close existing dashboards and reopen them after updating.

## Web UI

Run `~/.local/bin/hifi-control web`. Select a profile to start processing. Changes can interrupt playback briefly. The profile covers eligible stereo devices. The dashboard follows the default device and refreshes every three seconds while visible. Actual input, output, profile and algorithm delay appear during playback. The chart describes the fixed EQ. Dynamic adjustments, trim and peak limiting are excluded. Air falls back to Balanced when the filter clock differs from 48 kHz. High-rate requests apply to Balanced and Reference on supported wired outputs.

![Session dashboard showing a stereo test signal](control.png)

The controls run a transient user service. A profile change stops any active installed Hi-Fi Curve service for this session. **Off** stops processing and leaves login settings intact. Closing the dashboard leaves processing active. After three minutes without an authenticated request the dashboard server exits. Reopen it with the command above. To return to the saved login service, run `hifi-control off` then `systemctl --user start hifi-curve.service`. Use `hifi-curve on` only if you also want to enable autostart.

## Noctalia and Niri

Run the panel installer while Noctalia is running. The optional middle-click action preserves the default left-click audio panel, right-click mute and wheel volume. An existing middle-click assignment or a conflicting file is preserved. If you manage your own config, use `--noctalia` and merge this line into the existing actions table.

```toml
[widget.volume.actions]
middle = "panel-toggle rexllz/hifi-curve:panel"
```

Open the panel without a mouse using `noctalia msg panel-toggle rexllz/hifi-curve:panel`. The panel shows the effective filter rate, output rate and DSP delay. It can request profiles, toggle system mute and launch the Web UI. The [panel source](../noctalia/hifi-curve/) calls the controller by its installed path.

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
| `balanced`, `reference`, `game`, `air` | Select a session profile |
| `balanced-high`, `reference-high` | Request up to 192 kHz |
| `off` | Stop the preview or active user service for this session |
| `mute`, `volume/35` | Toggle mute or set the default output to 35%. Range 0–100 |
| `--version`, `--help` | Check installation and usage |

Volume and mute affect the real system output. Lower the listening level before switching. For route diagnostics across all outputs run `hifi-curve status --json`.

## Remove the integration

1. Stop the session with `~/.local/bin/hifi-control off` and close the dashboard.
2. If installed, disable the panel with `noctalia msg plugins disable rexllz/hifi-curve`. Remove only the installer-created `hifi-curve.toml` in the Noctalia config directory or the action you added by hand. Remove the `hifi-curve` plugin directory under the Noctalia data directory. Defaults are `~/.config/noctalia` and `~/.local/share/noctalia/plugins/hifi-curve`. Run `noctalia msg config-reload`.
3. Remove `~/.local/bin/hifi-control`. The engine can stay installed. See the [engine removal instructions](../README.md#install-for-one-user) for a full uninstall.
