<img src="docs/logo.svg" width="72" height="72" align="right" alt="">

# Hi-Fi Curve

[**Listen first**](https://rexllz.github.io/hifi-curve/?lang=en) · [**中文介绍与试听**](https://rexllz.github.io/hifi-curve/?lang=zh) · [Blind comparison](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en) · [Air 2 vs Film](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) · [Controls](docs/controls.md) · [Evidence](#evidence)

A local stereo playback filter for Linux. Use a five-band **EQ** to change tone, **Air 2** to add a little synthetic treble where a recording appears to lose it, or both. Switch both off to remove the session filters. Games, browsers and music players that follow normal PipeWire and WirePlumber routing can share these settings. Keep the physical headphones or speakers selected.

**0.4.0-dev · Source preview.** The [0.3.0 binary](https://github.com/rexllz/hifi-curve/releases/tag/v0.3.0) predates Air 2, the independent switches and the new routing checks. It has the earlier Game curve and fixed −5 dB trim. Lower the listening level before comparing. The current desktop build runs on the CPU with embedded models and a [local AutoEq table](data/README.md). It requires no GPU, account or network during playback.

```text
Native PipeWire / PulseAudio compatibility / routed ALSA
                       ↓
           WirePlumber stereo route
                       ↓
           optional Air → optional EQ
                       ↓
              existing device
```

## Try it without installing

[Listen to the same five seconds](https://rexllz.github.io/hifi-curve/?lang=en) through MP3, AAC, Opus or an artificial cutoff. Compare decoded input, Air 2 and the original. The [guide source](site/README.md) explains the plots and packaging.

[Open the listening room](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en). Turn other audio effects off for the comparison. Press A to hear the deliberately bandwidth-limited loop, then B to hear Air 2 on the same input. Every play starts at the beginning. Choose **As recorded** or load a local clip and try six blind preference rounds or a 12-trial ABX test. The [offline player](docs/browser.md) runs Rust in WebAssembly. Only the page's own clip is processed.

[![Listening room with the waveform, comparison controls and route information](docs/listening-room.png)](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en)

## Which version should I try?

| Use | Start here | DSP delay at 48 kHz |
| --- | --- | ---: |
| Games, instruments or live communication | Direct or EQ only | No extra buffer |
| Video, music and general listening | Air 2 with or without EQ | 5 ms |
| Comparing a familiar film or album | Try Film with the same EQ | 90.33 ms total |

**Film is an optional trial.** The second network uses a little future audio to adjust the treble predicted by Air 2. It affects all the apps on a filtered output, including while synthesis waits. Check voices against the picture. Choose **Air 2** again if you hear a delay or prefer the original result. The [blind comparison](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) aligns the sounds so you can assess tone. It cannot test lip sync. In a [separate Firefox test](docs/integration.md#picture-and-sound-in-a-browser), Film shifted the estimated audio–video offset by about 1–4 ms relative to direct playback across four configurations. A virtual output cannot predict the delay on your screen or headphones.

## Live dashboard and desktop controls

Check the [Linux prerequisites](#build-and-try) first. To use the dashboard, add systemd user services, `wpctl`, `xdg-open` and a graphical browser. Use a normal user checkout and review [the installer](install.sh). Noctalia and Niri are optional.

```sh
git clone --depth 1 https://github.com/rexllz/hifi-curve.git
cd hifi-curve
./install.sh
~/.local/bin/hifi-control web
```

1. A fresh install leaves processing off. Start a song or video and check **Current path**. Select **EQ** to use a matching headphone curve or a gentle general preset. [Flat](docs/controls.md#session-equalizer) sets all five weights to zero. Leave EQ on and switch between Flat and a preset. The dashboard blends changes over 20 ms without adding delay to playback.
2. With Air off, **Auto setup** selects EQ, Air 2 and a high-rate preference for wired devices. Use the individual switches to keep the current sample rate preference. A first Air switch selects Air 2. If a previous session has Classic selected, choose **Air 2** explicitly.
3. The switches show the request. The [status bar and panel](docs/controls.md#read-the-top-bar-at-a-glance) show the active path. **EQ+A1** (Classic), **EQ+A2** or **EQ+Film** indicates recent synthesis. **EQ** can mean Air is waiting. Mixing two streams or an uncertain input keeps the original, aligned signal and any selected EQ.
4. To stop the dashboard session, turn both switches off or run `~/.local/bin/hifi-control off`. Closing the tab leaves the effects running. An [upgrade](docs/controls.md#source-and-upgrades) can reuse a running preview's settings with `~/.local/bin/hifi-control reload`.

For the optional Noctalia panel use `./install.sh --noctalia`. The [volume shortcut](docs/controls.md#noctalia-and-niri) and [JSON bar widget](docs/controls.md#read-the-top-bar-at-a-glance) are independent. Leave submodules uninitialized for normal use. [Dependabot](data/README.md#updates) tracks AutoEq separately.

Expand the format line or hover the badge to [read the negotiated PCM format and channel count](docs/controls.md#read-the-top-bar-at-a-glance). This distinguishes two players even when both report 48 kHz. On a [Bluetooth call route](docs/controls.md#when-bluetooth-sounds-like-a-phone-call) check the reported transport codec and the output rate. The file codec and original bitrate usually remain unknown.

![Dashboard during a 48 kHz demonstration on a virtual 192 kHz stereo output](docs/control.png)

## Build and try

Use a current Linux session with PipeWire, its filter-chain and LADSPA support, WirePlumber smart filters and an active stereo sink. Tested with PipeWire 1.6.12 and WirePlumber 0.5.21. Build with stable Rust, Cargo, pkg-config, libclang and the PipeWire / SPA development headers. Arch provides them through its Rust toolchain, pkgconf, clang and PipeWire packages. On Debian-family distributions look for pkg-config, libclang-dev, libpipewire-0.3-dev and libspa-0.2-dev. The browser and SDL2 are optional integration-test clients.

```sh
git clone https://github.com/rexllz/hifi-curve.git
cd hifi-curve
cargo build --release --locked --features neural --workspace --lib --bins
./target/release/hifi-curve status
./target/release/hifi-curve run eq
```

Keep the terminal open. Start playback in any normal client, then run the status command in a second terminal. Look for incoming streams, two active return channels and no unexpected direct streams. The status command distinguishes application formats, the estimated filter clock and the sink format. A confirmed DSP delay means the server reports the expected frame count. Press **Ctrl+C** to stop the foreground session. Leave the sound card selected in the desktop. A mixer can list an additional filter endpoint while it runs.

In the table, use `target/release/` before a command to run it from the checkout. The session controller needs its service dependencies. The foreground trials are independent. Stop one before starting another.

| Command | Processing | Additional DSP delay at 48 kHz |
| --- | --- | ---: |
| `hifi-control off` | Both off, remove session filters | 0 ms |
| `hifi-curve run eq` | Device match or gentle five-band EQ | 0 ms |
| `hifi-curve run air-only` | Classic Air alone | 5 ms |
| `hifi-curve run eq-air` | Classic Air followed by EQ | 5 ms |
| `hifi-curve run air-only --adaptive` | Follow the live spectrum and output, leave EQ off | 5 ms |
| `hifi-curve run eq-air --film` | Air 2 with the optional second model followed by EQ | 90.33 ms |
| `hifi-curve run auto` | Adaptive Air, EQ and wired high-rate preference | 5 ms |
| `hifi-curve run eq --high-rate` | Suggest up to 192 kHz on a capable wired device | 0 ms |
| `hifi-curve run eq-air --high-rate` | Classic and EQ at supported rates, prefer high wired rates | 5 ms |

The two switches cover normal stereo playback across applications. They use no fixed attenuation or lookahead limiter. If a stereo frame exceeds full scale, only that frame is scaled to fit. Large boosts can still cause distortion and intersample overs. The old `balanced`, `reference`, `game` and `air` commands keep their previous behavior for compatibility, including the older limiter where applicable.

The neural build includes Classic, Air 2 and the optional Film stage. A plain `cargo build` omits them. A fresh per-user install includes the models and leaves Air switched off. **Playback runs on the CPU**. No GPU, vendor runtime or model download is required. For unprocessed routing, exit the foreground program or stop the service.

[Adaptive Air](docs/adaptive.md) looks for missing upper bands in the decoded samples, even when the application reports 48 kHz. It accounts for a narrow output, wireless playback and simultaneous streams. The original Air model remains the default for `air-only` and `eq-air`. A 192 kHz graph creates more samples per second. Synthesizing plausible high frequencies cannot undo lossy encoding or reproduce the original master. The [separate Rust trainer](training/README.md) can compare CPU and Vulkan speed locally.

Classic Air uses the same desktop route checks as Air 2. It runs only at 48 kHz by default. At 44.1 kHz with High rates off it falls back to EQ or dry playback without the Air delay. Enable **High rates** or add `--high-rate` to `air-only` or `eq-air` for [multirate playback](docs/design.md#multirate-air). Adaptive follows supported clocks even with the high-rate preference off. Air adds about 8.34 ms at 44.1 kHz and 6.67 ms at 88.2, 96, 176.4 or 192 kHz. These figures exclude system and hardware buffering. The model analyzes a 48 kHz copy. Only the estimated correction is converted back and added to the original signal. Unsupported rates keep the existing fallback.

## Install for one user

```sh
./install.sh
~/.local/bin/hifi-curve run
```

The installer copies both commands, the DSP library and a user unit. It preserves the service's existing enabled state and leaves a new install inactive. The optional `--without-neural` build is smaller. Add `~/.local/bin` to the shell search path if necessary. The foreground command works without systemd.

After stopping the foreground process, choose any of the following user-service actions.

```sh
hifi-curve on eq
hifi-curve on eq-air --adaptive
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
| Game audio lags | Select regular **Air 2** or EQ alone. The [Film delay notice](docs/film-game.png) depends on the player supplying a Game role. |
| The DAC stays at 48 kHz | Check the negotiated sink rate separately from the client format. Stop other playback before trying `eq --high-rate`. A 192 kHz transport cannot recover lost frequencies. |
| The sound becomes dull during calls | Check the Bluetooth profile and channel count. The filter skips headset call mode. |
| Air sounds harsh or changes little | Check the effective mode and compare at matched loudness. Air can leave an entire lossy recording unchanged when it does not detect a supported cutoff. |
| A `!` appears on the bar | The [peak guard](docs/peak-guard.png) scaled an overflowing stereo frame. Reduce EQ boosts or lower the player level if it keeps appearing. |
| Silence or unexpected volume | Lower the volume. End a foreground process with Ctrl+C or use `hifi-control off` for this session. Check direct playback before restarting. |

## Evidence

- **Ordinary playback.** [Air 2 results](docs/adaptive.md#final-87-recording-check) include 87 previously unused recordings. Of 855 degraded variants from the 57 with adequate reference treble, 392 reduced 12–20 kHz spectral magnitude error by at least one percentage point, 442 changed less and 21 worsened by that much. The mean improvement was 3.59 pp and the median was 0.42 pp. The strongest results were on low-bitrate MP3. Opus at 96 kb/s showed little change. This measures a spectral difference. Listener preference remains untested.
- **Latency and reliability.** [Isolated tests](docs/integration.md) cover SDL, Firefox, AAC and Opus playback, routed ALSA, link failures, policy restarts and five sustained runs on virtual outputs. These totaled 70 minutes with zero tracked PipeWire errors. At 48 kHz Air 2 adds 5 ms of DSP delay. [Film measurements](docs/integration.md#film-timing) cover the six supported graph rates. Physical latency, individual commercial games and specific DAC or Bluetooth combinations need local verification.
- **More processing time.** [84 training runs](training/studies/README.md) explored different context lengths, features and widths. [Four later runs](training/studies/calibration.md) taught a second stage to shape the correction. Neither heavier approach passed its full screen. The [5 ms versus 65 ms listening lab](https://rexllz.github.io/hifi-curve/listening-lab.html?lang=en) lets you compare the two complete systems.
- **Film trial.** [Eight further runs](training/studies/context.md) brought the initial search to 96 fits. On a separate 40-recording test, the selected second model reduced 12–20 kHz error by another 0.43 percentage points on average. Among 555 eligible degraded cases, 47 improved by at least a point over regular Air 2, 13 worsened by at least a point and the median difference was zero. On [two short films and a trailer](training/studies/soundtracks.md#results), the extra processing helped one mix slightly and trailed on two. Try regular Air 2 first. The [live controls](docs/controls.md) keep Film opt-in.
- **Later trials.** [177 additional fits](training/README.md) brought the total to 273. [Smaller alternatives](training/studies/compact.md#decision) fell short on Opus. A [third network](training/studies/reduce.md#outcome) helped some filtered examples and lost detail elsewhere. A [low-rate specialist](training/studies/pcm.md#outcome) made some individual clips worse. Playback still uses the two selected models for Film and just the first for Air 2.
- **Do the numbers track listening?** [ODAQ](training/studies/odaq.md) provides human scores for other audio. High-frequency error alone ranked the five processed inputs in each panel only loosely in line with those scores. Air 2 and Film both made some 12 kHz cuts worse. No one in that study rated either effect.
- **Reproduce.** See the [Air 2 model card](model/adaptive/README.md), [training guide](training/README.md), [signal path](docs/design.md), [security notes](SECURITY.md) and earlier [0.2](docs/validation.md) and [0.1](docs/results.md) reports. The test sets and metrics differ between generations.

## License

MIT for the project code and original learned weights. [Third-party notices](THIRD_PARTY.txt) cover the playback workspace. The optional trainer has its own dependency lockfile. PipeWire, WirePlumber, SDL, Firefox and the offline acquisition or encoding tools are separate system programs or libraries with their own licenses. The controller includes a [CC0 demo excerpt](control/assets/README.md). Aggregated input scores in the [ODAQ comparison](training/studies/odaq.md#credits) use CC BY 4.0. The adaptive model directory includes no recordings or third-party checkpoints. See [contributing](CONTRIBUTING.md) for release checks.
