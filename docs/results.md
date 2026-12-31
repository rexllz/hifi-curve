# 0.1 validation archive

For the current source build see [Air 2](adaptive.md) and [playback checks](integration.md). [0.2 validation](validation.md) covers the next historical renderer. To reproduce the historical figures below, use the v0.1.0 tag. The current session command exercises the updated test clients.

Reference run on 2026-12-29, Linux x86-64, Rust 1.101.0, PipeWire 1.6.12, WirePlumber 0.5.21, SDL 2.32.76 compatibility library, Firefox 162 and FFmpeg 9.1. The CPU was a Ryzen 9 9955HX. These are single-machine engineering measurements. See the [method](method.md) and raw tables below. No private music, microphone or desktop stream was recorded.

## How to repeat the checks

The application requires the build dependencies in the [README](../README.md). Tests additionally use the SDL2 development package. The isolated server uses a session D-Bus daemon, PipeWire tools, WirePlumber's policy profile, pipewire-pulse and pactl. The optional browser test uses a temporary Firefox profile.

```sh
cargo test --locked
cargo test --locked --all-features
cargo test --locked --all-features --example predictors
cargo build --release --locked --features neural
cargo run --release --locked --features neural --example session -- --browser --matrix
cargo run --release --locked --features neural --example session -- --browser --routes-only --stress
cargo run --release --locked --features neural --example bench > cpu.csv
```

Use the same feature set for the application, library and examples. The default session test launches the SDL mixer without a browser. The optional matrix adds rates and buffer sizes. The stress option repeats three-tap measurements. Test code writes rate and quantum metadata only to its own temporary server. Never install the test server configuration on a desktop.

### Additional compatibility probes

For a mixed-rate 32-bit Linux client and Firefox, see the [multilib checks](integration.md#a-32-bit-linux-client). The ALSA probe below requires aplay and the PipeWire ALSA plugin. It supplies a private PCM default. The optional Windows probe needs LLVM's lld-link, the Rust Windows MSVC target and a trusted 64-bit Wine loader with PulseAudio support. Build the Linux release above first. If using a custom Cargo target directory, place the Windows executable beside the release binary.

```sh
cargo run --release --locked --features neural --example session -- --browser --alsa
rustup target add x86_64-pc-windows-msvc
rustc --edition 2024 --target x86_64-pc-windows-msvc -O -C panic=abort \
  -C linker=lld-link -C link-arg=/entry:start -C link-arg=/subsystem:console \
  -C link-arg=/nodefaultlib tests/windows/xaudio.rs -o target/release/xaudio.exe
cargo run --release --locked --features neural --example session -- --browser --wine /absolute/path/to/wine
```

The standalone Rust Windows client builds a looping stereo [XAudio2 source voice](https://learn.microsoft.com/en-us/windows/win32/xaudio2/how-to--play-a-sound-with-xaudio2). The reference run used the Wine 11.0 loader provided by Proton Experimental. The fixture starts from an empty prefix with isolated audio sockets, a temporary home and no graphical session. It does not launch Steam, a full Proton runtime or a commercial game. A new prefix can require extra disk space and startup time.

## Routing and signal

The private server used a null stereo output. Native PipeWire SDL and PulseAudio-compatible Firefox Web Audio ran simultaneously. SDL was then restarted with its PulseAudio backend. Separate runs paired Firefox with a routed ALSA client and a Windows XAudio2 2.8 client under the Game profile. Each test required both clients in the filter, both return channels active and zero direct players. The final monitor had the intended tones on the intended channels, with opposite-channel amplitude below 5% of intended amplitude. The test also listened at the smart filter's input and return. It verified insertion during playback, another stereo device, a default-device move, unplug, 1- and 6-channel exclusions, controller and worker failure and restoration of direct links.

At 48 kHz, XAudio2 supplied 1,511 and 2,357 Hz at amplitude 0.024974 and Firefox supplied 431 and 941 Hz at 0.020000. Post-filter amplitudes were 0.014894, 0.015775, 0.010585 and 0.011339 at both the return and final monitor. Opposite-channel values rounded to zero at six decimals. This verifies audible-band samples in the virtual graph. It does not test acoustic output.

The high-rate case used 48 kHz SDL and Firefox clients on a 192 kHz simulated output. The test projects one second of each channel onto each source tone and its first image pair (48 kHz plus and minus the tone). At all three taps, each image was more than 60 dB below its tone. This checks specific spectral lines. It does not characterize the full stop band, restore lost content or measure a physical DAC.

The fixture also checked duplicate startup, and two simulated stereo sinks marked as Bluetooth. A music profile received a filter with no high-rate hint. A headset call profile received no filter even with two channels advertised. No wireless transmission or Bluetooth codec was involved.

The [30 timing cases](results/timing.csv) compare simultaneous dry and output taps. The worst normalized output error in this run was −81.78 dB. A −150 dB display value is the analysis floor. The null sink monitor itself measured one quantum behind the dry split. The added delay below subtracts that baseline. Each of the 24 processed cases also required the live filter rate and reported delay to match the expected values.

An earlier build published latency at the first audio block. During activation the server sometimes reported zero frames for Air at 48 kHz, even though the measured response was 296 frames late relative to direct playback. Publishing the initial value on activation fixed the discrepancy. A separate playback run with the installed binary and service restrictions confirmed the transition from 48 to 96, 44.1, 192 and back to 48 kHz, with 296, 80, 54, 96 and 296 frames reported.

| Graph rate | Tested quantums | Game | Balanced or Reference | Air |
| ---: | --- | ---: | ---: | ---: |
| 44.1 kHz | 256 | 0 | 54 frames / 1.22 ms | Uses Balanced |
| 48 kHz | 128, 256, 512 | 0 | 56 frames / 1.17 ms | 296 frames / 6.17 ms |
| 96 kHz | 512 | 0 | 80 frames / 0.83 ms | Uses Balanced |
| 192 kHz | 1,024 | 0 | 96 frames / 0.50 ms | Uses Balanced |

These are relative delays at the same graph settings. Different desktop schedules, connection buffering, device conversions, Bluetooth, USB and acoustic latency can all affect a real session. No commercial game title, physical DAC or Bluetooth headset is represented by the private fixture.

## Sustained two-client runs

For each profile, run the following in its own fresh session.

```sh
cargo run --release --locked --features neural --example session -- --browser --soak 600 balanced
cargo run --release --locked --features neural --example session -- --browser --soak 180 game
cargo run --release --locked --features neural --example session -- --browser --soak 180 air
```

| Profile | Quantum at 48 kHz | Active driver snapshots | Wall time in profiler | Max reported errors across active nodes |
| --- | ---: | ---: | ---: | ---: |
| Balanced | 256 | 600 | 599.04 s | 0 |
| Game | 128 | 180 | 179.01 s | 0 |
| Air | 256 | 180 | 179.01 s | 0 |

The counters cover the two clients, input, return and fixture driver. Tone placement was checked before and after the profiler interval. Continuous sample-for-sample correctness throughout the interval is outside this test. The source tones do not necessarily trigger high-band synthesis.

## Compute and headroom

[CPU measurements](results/cpu.csv) use repeated hot synthetic material, 60 seconds of audio per row. At 48 kHz with 128-frame blocks, the per-block budget is 2,667 µs. Measured 99th-percentile wall times were 2.04 µs for Game, 13.04 µs for Balanced and 21.45 µs for Air. No block in that run exceeded its budget. This excludes scheduling in other processes and provides no hard real-time guarantee. The FFT-dependent profile has content-dependent cost.

An intersample stress signal exceeded nominal full scale in the early game configuration. Moving from −2 to −5 dB trim brought its estimated peak from +2.375 to −0.625 dBTP. The Rust ebur128 estimate for Balanced was −0.987 dBTP. Different signals or downstream resampling may still exceed nominal peaks.

## Previously unseen recordings

See [per-file measurements](results/unseen.csv) and [acquisition, training and scoring](../model/README.md). All rows are retained, including regressions. No listening results are reported.

The 32-file tone panel moved toward the chosen five-band preference on 31 files. Mean preference distance went from 5.4113 to 5.3635 dB. Mean change from the unaltered, fixed-curve reference was 0.0612 dB. After a 3 dB presence cut, mean recovery error went from 0.5181 to 0.5197 dB with 15 improvements. For a 3 dB boost it went from 0.5980 to 0.5883 dB with 17 improvements. This supports a subtle preference effect and gives weak evidence for restoration.

Mean absolute high-band envelope error, lower is closer to the original.

| Input | Dry | 22% synthesis without gate | Air with gate | Improved / same / regressed vs dry |
| --- | ---: | ---: | ---: | ---: |
| Unencoded | 0.000 | 0.505 | 0.466 | 0 / 17 / 15 |
| AAC 96 kb/s | 11.494 | 8.778 | 9.224 | 27 / 3 / 2 |
| Opus 96 kb/s | 2.485 | 2.910 | 2.914 | 8 / 16 / 8 |

Numbers of changes refer to the stored seven-decimal measurements. They include tiny changes. Relative residual level exceeded −60 dB on 3 unencoded, 12 AAC and 2 Opus recordings with the gate, compared with 4, 14 and 4 without it. The gate trades some AAC recovery for lower intervention. The clean penalty and worse mean Opus result argue against enabling synthesis by default. The error uses the same bands as the training objective. Absolute fidelity, listener preference and localization need separate evaluation.

## Does the network beat a simpler predictor?

The [420-row comparison](results/predictors.csv) uses a linear model trained on the same features and examples. First compare prediction errors in dB on clean and AAC 64, 96 and 160 kb/s combined. Each active time-band target has equal weight in this table. The neural predictor is frozen throughout.

| Split | Recordings | Active frames | Zero correction | Linear | Neural |
| --- | ---: | ---: | ---: | ---: | ---: |
| Training | 14 | 521,014 | 3.866 | 2.376 | 1.575 |
| Validation | 3 | 113,504 | 8.356 | 4.487 | 3.291 |
| Earlier test | 8 | 293,383 | 6.625 | 3.437 | 2.998 |
| Independent panel | 32 | 1,170,245 | 7.385 | 4.996 | 4.528 |

The neural advantage over the linear model narrows on the independent panel. Neural prediction error rises from 1.575 to 4.528 dB. The zero-correction error also rises sharply, indicating different input distributions. Overfitting remains a concern. The experiment cannot attribute the whole difference to it.

Next compare **rendered** 12–20 kHz envelope errors using the same gate and mixing rule. Each file has equal weight per condition. All bitrates are in kb/s. The final column counts strictly lower stored errors for Air versus the linear renderer.

| Condition | Dry | Linear | Air | Air lower than linear |
| --- | ---: | ---: | ---: | ---: |
| Unencoded | 0.000 | 0.236 | 0.466 | 7 / 32 |
| AAC 64 | 13.562 | 11.529 | 10.914 | 26 / 32 |
| AAC 96 | 11.494 | 9.730 | 9.224 | 23 / 32 |
| AAC 160 | 4.128 | 4.016 | 3.950 | 24 / 32 |
| MP3 96 | 12.458 | 10.736 | 10.104 | 25 / 32 |
| Opus 64 | 2.983 | 3.148 | 3.386 | 7 / 32 |
| Opus 96 | 2.485 | 2.671 | 2.914 | 6 / 32 |
| Opus 160 | 1.311 | 1.513 | 1.761 | 8 / 32 |
| AAC 96 then Opus 96 | 11.393 | 9.844 | 9.383 | 23 / 32 |
| AAC 96 plus intact recording | 5.456 | 4.923 | 4.913 | 16 / 32 |

For the mixed signal the neural advantage over the linear renderer averaged only 0.01 dB. On the unencoded panel and all three single-generation Opus conditions, even the linear renderer increased mean error compared to dry playback. A second-generation Opus stream behaves differently from single-generation Opus. These results support keeping synthesis opt-in. They do not support enabling it automatically according to a browser, application, file extension or transport codec. See the [protocol](method.md) for the exact mixtures and limitations.
