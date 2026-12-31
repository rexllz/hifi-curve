<img src="docs/logo.svg" width="72" height="72" align="right" alt="">

# Hi-Fi Curve

[Interactive preview ↗](https://rexllz.github.io/hifi-curve/)

A small Rust playback processor for Linux. Games, browsers and music players that use normal WirePlumber routing share the filter for their selected stereo device. Existing streams can move into the filter while playing. The physical sink remains the desktop default.

**Development build 0.4.0-dev** runs locally with an optional user service. The audio path requires no account, telemetry or network access. With EQ enabled, the default uses a [local AutoEq match](data/README.md) or a mild generic curve. Manual settings take priority. Neural high-band synthesis requires explicit selection.

```text
Native PipeWire / PulseAudio compatibility / routed ALSA
                 │
        WirePlumber smart policy
                 │
      stereo bus for the chosen device
                 │
      optional Air → optional EQ → sample guard
                 │
        existing physical output
```

[Download 0.3.0](https://github.com/rexllz/hifi-curve/releases/tag/v0.3.0) · [Validation and failure cases](docs/validation.md) · [Model and training](model/README.md) · [Security](SECURITY.md)

## Live dashboard and desktop controls

The development build includes a [five-band EQ](docs/controls.md#session-equalizer) and removes fixed attenuation from every profile. Use the current source checkout and `./install.sh` for these features. The **0.3.0** binary download still has the old Game curve and fixed −5 dB trim. Lower your listening level before comparing versions.

The [Web UI and Noctalia panel](docs/controls.md) provide independent EQ and Air switches and volume controls. **Auto setup** combines Adaptive Air, EQ and a wired high-rate preference. Compare the [same local music excerpt](docs/controls.md#audition-a-preset) with and without a 10 kHz low-pass. Each press restarts playback at zero. The dashboard shows PCM rates, DSP delay and recent synthesis activity. Noctalia and Niri are optional.

[Download the Linux x86-64 bundle](https://github.com/rexllz/hifi-curve/releases/download/v0.3.0/hifi-curve-0.3.0-linux-x86_64.tar.gz) for glibc 2.43+ and follow the [checksum and install instructions](docs/controls.md#prebuilt-bundle). To build from source with the prerequisites below, use the following commands.

```sh
git clone --depth 1 https://github.com/rexllz/hifi-curve.git
cd hifi-curve
./install.sh
~/.local/bin/hifi-control web
```

The normal clone includes the generated EQ table. Leave submodules uninitialized. [Dependabot](data/README.md#updates) tracks AutoEq separately from playback.

For Noctalia, use `./install.sh --bind-volume` to open the panel with a middle click on the volume icon. The controller uses systemd user services, wpctl and xdg-open. The installer leaves processing off on a fresh setup.

![Hi-Fi Curve desktop controller](docs/control.png)

## Try it without installing

Download `listening-room.html` from the release, open it locally and choose a file. Compare Original, Reference, Game, Balanced and Air at matched loudness. The [offline player](docs/browser.md) runs the Rust engine in WebAssembly and includes an ABX test. It affects only the selected clip. Stop any system filter before comparing.

## Build and try

Use a current Linux session with PipeWire, its filter-chain and LADSPA support, WirePlumber smart filters and an active stereo sink. Tested with PipeWire 1.6.12 and WirePlumber 0.5.21. Build with stable Rust, Cargo, pkg-config, libclang and the PipeWire / SPA development headers. Arch provides them through its Rust toolchain, pkgconf, clang and PipeWire packages. On Debian-family distributions look for pkg-config, libclang-dev, libpipewire-0.3-dev and libspa-0.2-dev. The browser and SDL2 are optional integration-test clients.

```sh
git clone https://github.com/rexllz/hifi-curve.git
cd hifi-curve
cargo build --release --locked
./target/release/hifi-curve status
./target/release/hifi-curve run eq
```

Keep the terminal open. Start playback in any normal client, then run the status command in a second terminal. Look for incoming streams, two active return channels and no unexpected direct streams. The status command distinguishes application formats, the estimated filter clock and the sink format. A confirmed DSP delay means the server reports the expected frame count. Press **Ctrl+C** to stop the foreground session. Leave the sound card selected in the desktop. A mixer can list an additional filter endpoint while it runs.

The following commands are individual trials. Stop one before starting another.

| Command | Processing | Additional DSP delay at 48 kHz |
| --- | --- | ---: |
| `hifi-control off` | Both off, remove session filters | 0 ms |
| `hifi-curve run eq` | Fixed five-band EQ | 0 ms |
| `hifi-curve run air-only` | Neural synthesis alone | 5 ms |
| `hifi-curve run eq-air` | Air followed by fixed EQ | 5 ms |
| `hifi-curve run air-only --adaptive` | Follow the live spectrum and output, leave EQ off | 5 ms |
| `hifi-curve run auto` | Adaptive Air, EQ and wired high-rate preference | 5 ms |
| `hifi-curve run eq --high-rate` | Suggest up to 192 kHz on a capable wired device | 0 ms |
| `hifi-curve run eq-air --high-rate` | Keep Air and EQ at supported graph rates, prefer high rates on wired outputs | 5 ms |

The two switches cover normal stereo playback across applications. Neither adds fixed attenuation, adaptive EQ or a lookahead limiter. If a stereo frame exceeds full scale, only that frame is scaled to fit. Large boosts can still cause distortion and intersample overs. The old `balanced`, `reference`, `game` and `air` commands keep their previous behavior for compatibility, including the older limiter where applicable.

To include both Air models in a source build, use `cargo build --release --locked --features neural --workspace --lib --bins`. The default cargo build omits the FFT dependency and the models. The per-user installer includes both and leaves Air switched off. **Playback runs on the CPU**. No GPU, vendor runtime or model download is required. For unprocessed routing, exit the foreground program or stop the service.

[Adaptive Air](docs/adaptive.md) looks for missing upper bands in the decoded samples, even when the application reports 48 kHz. It accounts for a narrow output, wireless playback and simultaneous streams. The original Air model remains the default for `air-only` and `eq-air`. A 192 kHz graph creates more samples per second. Synthesizing plausible high frequencies cannot undo lossy encoding or reproduce the original master. The [separate Rust trainer](training/README.md) can compare CPU and Vulkan speed locally.

Classic Air runs only at 48 kHz by default. Enable **High rates** or add `--high-rate` to `air-only` or `eq-air` for [multirate playback](docs/design.md#multirate-air). Adaptive follows supported clocks even with the high-rate preference off. Air adds about 8.34 ms at 44.1 kHz and 6.67 ms at 88.2, 96, 176.4 or 192 kHz. These figures exclude system and hardware buffering. The model analyzes a 48 kHz copy. Only the estimated correction is converted back and added to the original signal. Unsupported rates keep the existing fallback.

## Install for one user

```sh
./install.sh
~/.local/bin/hifi-curve run
```

The installer copies both commands, the DSP library and a user unit. It preserves the service's existing enabled state and leaves a new install inactive. The optional `--without-neural` build is smaller. Add `~/.local/bin` to the shell search path if necessary. The foreground command works without systemd.

After stopping the foreground process, choose any of the following user-service actions.

```sh
hifi-curve on eq
hifi-curve on air-only
hifi-curve on eq --high-rate
hifi-curve status --json
hifi-curve off
```

`on` restarts the service and enables login startup. Stop a dashboard preview with `hifi-control off` first. Bare `on` reuses the last saved profile. New settings are written to `service-v4.conf` so an older installation can keep reading its original file. If a service command fails, the CLI tries to restore the previous profile and session state. `off` stops the service and disables autostart. Profile changes re-create the filters, so a short interruption is possible. No daemon restart or system-level installation is needed.

To remove the [optional controls](docs/controls.md#remove-the-integration), stop the preview and remove any volume binding first. To remove the engine, run `hifi-curve off`, delete just the following files and run `systemctl --user daemon-reload`. The configuration root follows XDG_CONFIG_HOME, normally `~/.config`.

- `~/.local/bin/hifi-curve`
- `~/.local/lib/hifi-curve/libhifi_curve.so`
- `~/.config/systemd/user/hifi-curve.service`
- `~/.config/hifi-curve/service-v4.conf` and the older `~/.config/hifi-curve/service.conf` if saved

## Rates, routing and limits

* The native Rust controller follows sink changes through the PipeWire registry. It matches a device by its temporary PipeWire object number. The filter runs in a separate PipeWire client with a Rust LADSPA module. Closing it returns routing to WirePlumber. The service retries a failed process with a limit of three starts per minute.
* Device-backed stereo FL/FR sinks are eligible. A two-channel sink without positions is accepted. Mono headset calls, true surround sinks, existing virtual endpoints and microphone chains are left alone. A game already downmixed to stereo is eligible. Stereo Bluetooth can be processed before encoding. No codec, profile, volume or default device is chosen by the program.
* ALSA hardware-exclusive, encoded passthrough, manual JACK connections, unusual policies, virtual-device chains and role-specific routing can bypass the effect. Check actual links. A direct path is useful for bit-transparent listening. The active filter changes samples.
* `--high-rate` checks advertised raw stereo formats, in order 192, 176.4, 96 and 88.2 kHz. It sets a PipeWire rate suggestion only on eligible wired outputs. The graph may decline it while busy or if a rate is absent from the server's allowed set. A filter can influence the shared graph quantum and rate when active. Source and sink formats can differ. `status` reports negotiated PCM formats, which do not identify the original master or prove a downstream DAC clock.
* In legacy peak-protected profiles at 44.1/48 kHz, 4× windowed-sinc interpolation estimates peaks between samples. At 88.2/96 kHz it uses 2×. This detector leaves samples at the graph rate. The transport conversion for a higher-rate graph is performed by PipeWire. The optional recommendations in [the design notes](docs/design.md) describe resampling quality settings. No process forces system metadata.
* There is no universal measured headphone correction. The reference describes a musical preference from seven example excerpts. Low-bitrate artifacts, channel mapping errors and headset call mode need separate diagnosis.

## Troubleshooting

| Symptom | First check |
| --- | --- |
| No effect in a game or browser | Run `hifi-curve status` during playback. Confirm a stereo device, incoming streams and both return links. Check for a direct or exclusive route. |
| The DAC stays at 48 kHz | Check the negotiated sink rate separately from the client format. Stop other playback before trying `eq --high-rate`. A 192 kHz transport cannot recover lost frequencies. |
| The sound becomes dull during calls | Check the Bluetooth profile and channel count. The filter skips headset call mode. |
| Air sounds harsh or changes little | Check the effective mode and compare at matched loudness. Air can leave an entire lossy recording unchanged when it does not detect a supported cutoff. |
| Silence or unexpected volume | Lower the volume and stop the foreground process or run `hifi-curve off`. Confirm normal direct playback before restarting. |

## Evidence

In the [Adaptive Air evaluation](docs/adaptive.md#held-out-recordings), 146 of 270 degraded variants reduced 12–20 kHz magnitude error by at least one percentage point. Two worsened by that much. These variants share 18 recordings with enough reference treble. The report includes all 26 test recordings, unencoded controls and an independent linear baseline. Listener preference remains untested.

The [0.2 evaluation](docs/validation.md) uses a different metric and recording set. Classic Air reduced mean 12–20 kHz envelope error on AAC 96 kb/s from 11.699 to 10.751 dB across 32 recordings. Opus 96 showed no measurable benefit.

The isolated playback matrix tests Firefox alongside SDL clients on a virtual sink. The earlier report also covers routed ALSA and a Windows XAudio2 probe through Wine. Commercial games and physical playback latency remain unverified.

Read the [earlier results and reproduction commands](docs/results.md), [evaluation protocol](docs/method.md), [model card](model/README.md) and [research notes](docs/research.md). The [browser lab](docs/browser.md) runs the same DSP offline on your own clips.

[![Offline listening room with a six-second stereo clip and the Balanced EQ response](docs/listening-room.png)](docs/browser.md)

## License

MIT for the project code and original learned weights. [Third-party notices](THIRD_PARTY.txt) cover the playback workspace. The optional trainer has its own dependency lockfile. PipeWire, WirePlumber, SDL, Firefox and the offline acquisition or encoding tools are separate system programs or libraries with their own licenses. The controller includes a [CC0 demo excerpt](control/assets/README.md). The adaptive model directory includes no recordings or third-party checkpoints. See [contributing](CONTRIBUTING.md) for release checks.
