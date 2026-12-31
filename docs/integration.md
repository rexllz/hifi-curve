# Playback checks for the 0.4 development build

Run from the project root as a normal user. Use a local PipeWire and WirePlumber installation with filter-chain, pipewire-pulse, ALSA's PipeWire plugin, SDL2, D-Bus, Firefox, FFmpeg with AAC and libopus, aplay and PipeWire's command-line tools. The fixture launches a temporary session bus and a separate sound server with virtual outputs, sample-rate policy, loopback monitors and a fresh browser profile. Stop on a failed command. Never install the fixture configuration on a desktop.

```sh
cargo build --release --locked --features neural --workspace --lib --bins --example session --example bench
probe=target/release/examples/session
"$probe" --controls
"$probe" --eq-only --headroom
"$probe" --headroom
"$probe" --adaptive --headroom
"$probe" --film --headroom
"$probe" --policy-restart
"$probe" --demo
"$probe" --multirate --browser --matrix
"$probe" --adaptive --controls
"$probe" --adaptive --policy-restart
"$probe" --adaptive --media
"$probe" --adaptive --demo
"$probe" --autoeq
"$probe" --alsa --browser
"$probe" --browser --matrix
"$probe" --adaptive --browser --matrix
"$probe" --film --controls
"$probe" --film --policy-restart
"$probe" --film --browser --matrix
"$probe" --film --media
"$probe" --film --demo
"$probe" --tails
"$probe" --adaptive --tails
"$probe" --film --tails
"$probe" --browser --routes-only --stress
```

## What to verify

- **Headroom** sends a deliberately loud 2.3 kHz test tone only to a private null output with a +4 dB band. It checks the same warning on the worker, controller and bar, expiry during a quieter passage, a new event, removal on stop and a quiet replacement at the same rate. The EQ-only test also runs without the neural build. Never send this fixture to headphones or speakers.
- **Controls** compares JSON status with the bar command on the same graph. For Classic, check the 44.1 kHz fallback without the rate bridge and the active `EQ+A1` badge at 48 kHz. Exercise active synthesis, a second player, speech, mono, production audio, a music player tagged as a link group or virtual stream, missing or crossed input and return channels, direct playback, EQ and a call layout. Change the default 36 times while reading 90 snapshots. A stale mute or volume request must leave the new output untouched. Idle settings stay visible in the tooltip. Pin a 44.1 kHz stream to another output. Check that the separate line retains its 44.1 kHz PCM format during concurrent playback and after pausing the default. It should clear when the pinned client exits. On the default output verify single-stream sample type and channel count, two distinct entries for overlapping streams at the same rate, a mono explanation, and no stale format at idle. A second stream clears the activity reading. A preview reload request must leave a foreground session running. To reproduce a channel swap on the private graph, disconnect both return links and connect FL to FR and FR to FL. Verify that the path immediately loses its verified status and becomes direct after the fault persists. Repeat between the stereo player and filter input. Both cases must preserve the running controller and allow a new session. With Film selected, use `pw-link` on the private graph to connect both player outputs directly to the corresponding fixture playback ports while leaving their filtered links intact. The duplicate must lose verified status and fall back to one direct link per side. WirePlumber may log that it cannot create links already owned by the test. Monitor taps and separate players are controls. Repeat the lost-input check on a mono player routed to two ports. The feedback-cycle tests operate on synthetic graph data only.
- **Policy restart** keeps a single silent 32 kHz stereo client and the controller running across three stops and starts of the private WirePlumber process. Each stop must remove the filter and meter. Each restart must restore the verified route. Stopping the controller must leave the same client playing directly. Sound can be interrupted until a session manager returns.
- **HTML media** plays a local 96 kb/s AAC or Opus clip in Firefox. It compares normal routing with a filtered route. Change the default output three times. Stop and reattach the filter three times while playback continues. Removing the current device is a separate check. The browser may pause when a headset disappears. Compare with direct playback and check a fresh client on the surviving device. No command tries to resume the user's player.
- **Demo** checks both versions of the shared [CC0 clip](../control/assets/README.md) and automatic stop. **AutoEq** checks matching on hotplug, unknown devices and manual override.
- **ALSA** sends aplay through the PipeWire PCM plugin while Firefox is playing. Three stereo taps check both channels on input, return and output. A monitor of the filter must leave the playback route intact. An application holding an exclusive ALSA hardware device bypasses this test.
- **Stream boundaries** uses `--tails` to send 24,000, 27,381 and 3,690 frames through three consecutive players. The final sound is shorter than Film's buffering. The virtual output must contain all three runs in order, with no extra audio. Repeat directly, with regular Air 2 and with Film.
- **Matrix** measures timing and channel integrity across rates and quantum sizes. The browser and SDL exercise both PulseAudio compatibility and native PipeWire. The ordinary run includes negative tests for competing sessions, missing devices, forced controller termination and a killed worker. The Adaptive run checks mixed inputs, wireless limits, live changes in PCM rates and the separate 48 kHz model path. The high-rate pass checks a native 39 kHz test tone at 192 kHz.

## Player sample rates

With the build and `probe` variable above, run in Bash.

```sh
for mode in --adaptive --film; do
    "$probe" "$mode" --pcm-inputs
    "$probe" "$mode" --pcm-inputs --high-rate
done
```

The [probe](../examples/session/pcm.rs) sends signed 16-bit stereo bursts through normal PipeWire conversion links to a virtual output. It checks the negotiated input and graph rates, the matching model report, the reported delay, the controller's playback fields and the bar. Each new player overlaps the previous one. Air must hold with EQ active for the overlap, then track the remaining player. The last stop must clear the input format and addition. These tests check routing and activity only. They do not score sound quality.

All four runs passed on 48 and 192 kHz graphs. We saw 36 mixed holds and 40 single-player readings. At 16, 22.05, 24, 27.013 and 32 kHz the model added signal to this fixture. It stayed dry with EQ at 8, 44.1, 48 and 96 kHz. The test repeats 16 kHz at the end. The uncommon 27,013 Hz request checks the rate is discovered without a table of client formats. These observations depend on the signal and the resampler's transition band.

## Changing EQ during playback

With the build and `probe` variable above, run the following in Bash.

```sh
for mode in --eq-only '' --adaptive --film; do
    "$probe" --retune $mode
    "$probe" --retune $mode --high-rate
done
```

The probe runs the real controller and workers on private virtual outputs. A fixture supplies the session manager's read-only description of the running preview. It feeds a 2,300 Hz quadrature stereo tone and applies six changes to the middle band, including a jump between +4 and −4 dB. Check both the controller and status badge, then compare sample phase, stereo gain and slope across the recording. The probe also exercises per-device automatic EQ and the loss of the shared curve.

All eight runs passed. Each measured six 20 ms transitions, totaling 5,760 moving frames at 48 kHz or 23,040 at 192 kHz, without a detected skip, repetition or stereo mismatch. The measured loopback offsets stayed at 256 / 1,024 frames for EQ, 496 / 2,304 for EQ with Classic or regular Air 2, and 4,592 / 18,688 for EQ with Film, respectively. Subtract the EQ path to isolate the DSP buffering. A real device and a browser have separate queues. Changing the renderer or bypassing the whole filter still reconnects.

## Checking the size of an edit

Run `cargo test --locked --features neural --lib addition`. A stereo fixture compares the measured power ratio to a separate subtraction of the known input and the final aligned Air-only output. It checks Classic, regular Air 2 and Film at all six clocks. A second engine with five different EQ gains must report the same addition. A new or held route must clear the reading. The `--controls` probes also check the real worker, bar and dashboard during playback and after a second stream starts.

To check the short-hop behavior manually, play the cut demo with EQ and Film on a dashboard preview. Compare `sink.air_status` and `playback` from a **single** `hifi-control status` call. Inspect samples with a verified route, a numeric addition and a positive activity percentage. During a brief quiet, uncertain or no-gap hop in one such sample, the badge should still say EQ+Film. On a new mixed route the badge should immediately return to EQ and the extra signal reading should disappear. Two separate commands can capture different music.

## Sustained playback

```sh
"$probe" --adaptive --live-soak 12
"$probe" --adaptive --live-soak 600 --high-rate
"$probe" --adaptive --soak 600 eq-air --browser
"$probe" --film --live-soak 1200
"$probe" --film --live-soak 1200 --high-rate
"$probe" --film --soak 600 eq-air --browser
```

The live probes stream a 10 kHz low-pass copy of the demo at 48 kHz. The probe waits for verified synthesis, samples route and activity about once per second, and checks the profiler's graph error counts. With `--browser` the probe runs two independent clients. Air 2 holds synthesis during a mix. The fixture checks tone placement at both ends of this run. A sampled activity count is not the percentage of audio changed.

### Reference runs

Two simultaneous ten-minute runs used separate virtual servers on the same Linux x86-64 host with PipeWire 1.6.12 and WirePlumber 0.5.21. Each observed 600 active snapshots with `pw-top`. No tracked node reported an error.

| Input | Virtual output | Quantum | Decision |
| --- | ---: | ---: | --- |
| One 48 kHz low-pass demo | 192 kHz wired | 1,024 frames | 598 verified route reads, 382 active at the sampled instant |
| Firefox and SDL | 48 kHz | 256 frames | Mixed playback through EQ, Air 2 held |

Neither run emitted a WirePlumber assertion during playback or orderly removal. In a separate stress test the deliberate controller and worker kills could still produce policy warnings. The [timing CSV](results/adaptive/timing.csv) includes 24 direct, Air 2 and EQ + Air 2 measurements. See the [CPU runs](adaptive.md#real-time-budget) for callback cost.

### Film timing

Three further virtual runs with Film selected recorded zero errors on the tracked PipeWire nodes and no policy warnings during playback or orderly shutdown. The 48 and 192 kHz single-source runs used 20 minutes each. The mixed run used 10 minutes. Some activity snapshots can fall between readings.

| Input | Output | Quantum | Active profiler snapshots | Verified route reads | Adding at read time |
| --- | ---: | ---: | ---: | ---: | ---: |
| One filtered 48 kHz demo | 48 kHz | 256 | 1,200 | 1,196 | 955 |
| One filtered 48 kHz demo | 192 kHz | 1,024 | 1,200 | 1,196 | 968 |
| Firefox and SDL | 48 kHz | 256 | 600 | Mixed, EQ only | Held |

These are completed runs. A previous test supervisor interrupted two private sessions, so those partial runs are excluded. The current harness isolates its runtime directory and requests child shutdown if its parent disappears.

The [Film transfer matrix](results/adaptive/film-timing.csv) compares graph taps in one buffer. With a 48 kHz graph and a 256-frame quantum, direct playback took 256 frames and Film took 4,592 frames (95.67 ms). PipeWire reported the 4,336-frame difference. At 192 kHz and a 1,024-frame quantum the taps measured 18,688 frames (97.33 ms). The reported difference was 17,664 frames. The paired 39 kHz pilots remained at 0.06 amplitude. A 48 kHz client on this virtual output still had only its original bandwidth plus any synthesized correction.

For session tests, turn on Air, choose Film and play the cut demo. Check for confirmed delay, the selected renderer and a matching active badge during a suitable passage. Change the curve, cycle the rate preference, break a stereo link, retry and reload. Confirm Film survives. Simulate failure starting the next transient unit and check the previous Film settings are restored. Then turn Air off and back on. Regular Air 2 must return. Test Auto setup from direct playback as well.

## Picture and sound in a browser

**Film still buffers about 90 ms.** That figure describes processing cost in time. A video player can schedule the picture to match the audio clock. Games, live monitoring and other interactive applications cannot rely on that compensation.

We tested the timing difference in headless Firefox with a new private profile, PipeWire's PulseAudio interface and a virtual stereo output. Each 12-second clip pairs 23 flashes with pulses, at half-second intervals, on a quiet bed of [minifunk](../control/assets/README.md). Both clips use 24 fps video and a 48 kHz, 128 kb/s stereo track. The first pairs H.264 with AAC and the second VP9 with Opus. We tried direct playback, Air 2 and Film without EQ. A fourth version deliberately puts the audio 100 ms late and plays directly to check that the method detects an offset.

For every pulse, subtract the browser's [expected display time](https://developer.mozilla.org/en-US/docs/Web/API/HTMLVideoElement/requestVideoFrameCallback) of the matching video frame from the estimated arrival time at the output monitor. Timing includes a blocking reader, the monitor adapter and a 256-frame capture block at 48 kHz. Exclude missing video callbacks. Reject trials with a clock discontinuity, missing pulses or fewer than two-thirds of the pairs. Take the median within each trial. Subtract the direct median for the same repeat, codec and rate. Each table entry is the median of those four paired differences, in ms. Positive means audio moved later relative to video.

| Input | Virtual output | Air 2 | Film | Deliberately late by 100 ms |
| --- | ---: | ---: | ---: | ---: |
| AAC | 48 kHz | −0.94 | +1.12 | +101.00 |
| AAC | 192 kHz | +8.00 | +4.16 | +102.09 |
| Opus | 48 kHz | −2.60 | +2.34 | +100.61 |
| Opus | 192 kHz | +4.60 | +1.66 | +98.35 |

[All 1,472 markers](results/adaptive/av-sync.csv) matched over 64 trials. Individual Film trial differences ranged from −1.24 to +5.10 ms. In this setup the extra film buffer did not appear as a comparable offset in the browser. The jitter is large enough to obscure differences of several milliseconds. This probe cannot observe real screen presentation, sound from the headphones, Bluetooth buffering or a person's perception of lip sync. Treat the values as approximate. Check a familiar close-up on the actual output. If speech lags, turn Film off.

To repeat, use the neural session build above, FFmpeg with libx264, libvpx-vp9, AAC and libopus, and a Firefox build that decodes both files. Use `--delayed-pulses` on the direct path only. These commands cover one codec and clock. Substitute `opus` for `aac` and repeat both with `--high-rate` for the 192 kHz graph. The fixture forces a 256-frame graph quantum at 48 kHz and 1,024 at 192 kHz. We rotated the first path once per repeat and tested both rates of AAC then Opus for each path. We ran the fixture on one half of a multicore CPU while separate model experiments ran on the other half.

```sh
cargo test --release --locked --features neural --example session
"$probe" --av-sync aac
"$probe" --av-sync aac --adaptive
"$probe" --av-sync aac --film
"$probe" --av-sync aac --delayed-pulses
```

## A 32-bit Linux client

A separate Rust program uses the [ALSA PCM interface](https://www.alsa-project.org/alsa-doc/alsa-lib/group___p_c_m.html). It drives two tones as **44.1 kHz signed 16-bit stereo** through the 32-bit PipeWire PCM plugin. This requires the Rust i686 target, a working multilib linker, 32-bit libasound, the matching ALSA plugin and PipeWire libraries. The client checks that the private test paths are present. Run only via the session fixture.

```sh
rustc --edition 2024 --target i686-unknown-linux-gnu -O -D warnings \
  tests/linux/alsa32.rs -o target/release/alsa32
"$probe" --alsa32
"$probe" --alsa32 --adaptive
"$probe" --alsa32 --film
"$probe" --alsa32 --adaptive --browser
"$probe" --alsa32 --film --browser
"$probe" --alsa32 --adaptive --browser --high-rate
"$probe" --alsa32 --film --browser --high-rate
"$probe" --alsa --film --browser
```

All eight runs passed. The legacy Game route and each Air 2 variant preserved both tones on the correct channels. Adding Firefox kept EQ on and held synthesis. Removing the filter restored direct playback on the same device. The virtual output followed 44.1 kHz for the 32-bit client in the normal-rate tests, even with a second 48 kHz client, and 192 kHz when forced. The high-rate checks measured the first images around both input rates. This covers a real 32-bit audio ABI and a simulated workload. A specific game or compatibility layer still needs a separate check. See the [optional Wine probe](results.md#additional-compatibility-probes).

## Interpretation

A 48 kHz input or a 192 kHz virtual output describes PCM clocks in the graph. These tests do not identify the original compressed file, verify a DAC display or measure headphones, Bluetooth transport, acoustic delay or quality preference. A game may use a different API, layout or policy. Use the optional [Wine probe](results.md#additional-compatibility-probes) with an isolated, trusted runtime for additional coverage.

Removing a stream and changing a smart-filter override together could trigger a `wp_properties_get` assertion in WirePlumber 0.5.21 during its filter rescan. A 25 ms policy grace period before removing the override brought the count from 60 to zero across 15 repetitions each of `--adaptive --routes-only` on this machine. The worker stops adding treble on retirement and remains available for reconnection. See the [shutdown sequence](design.md#routing). Killing a process with SIGKILL prevents a graceful shutdown and can still trigger a policy warning. Check for restored playback and a working subsequent session.

In the media probe, ordinary filter removal kept Firefox playing. Completely removing the selected virtual device paused Firefox both directly and with Hi-Fi Curve. Press Play again after checking the new destination. A later playback stream must work without restarting WirePlumber.

## Dashboard recovery

```sh
cargo test --locked -p hifi-control dashboard_recovers_and_rejects_stale_gestures -- --ignored
```

This optional check opens a temporary headless Firefox profile against a loopback server. It serves the actual panel with a test script that substitutes synthetic replies for all control requests. No playback server or desktop login is needed. The test covers clearing PCM, volume, warnings and pending EQ edits on disconnect, restoring them from a fresh reading, preserving the original device reference during mute and volume gestures, and ignoring a delayed poll after a newer action. The separate `--controls` probes verify the backend's response to stale references on real PipeWire graphs.

For a manual check, turn on Film, play a stereo stream tagged with the Game role and watch the [latency notice](film-game.png). The panel, dashboard and bar tooltip should show the same advice even during silence. Select regular Air 2. At 48 kHz the buffering should return from 90.33 to 5 ms and the notice should disappear. Direct and untagged players must not trigger it.

## Session upgrade and outage checks

Use an isolated user session with the dashboard and a disposable audio server. Start from off. A reload must fail without starting anything. Select Auto setup and Warm. Run `hifi-control reload` and check that the process changes but the two switches, Air 2, Warm and the wired preference survive. Inject one failed preview launch in a test manager and verify that the retry restores the prior choices. A repeated failure needs manual recovery with working binaries.

With the preview running, direct only the test controller at a nonexistent PipeWire socket. The bar must show `?`. The `off` command must still stop the managed preview, report an unavailable route and leave login startup unchanged. Restore the connection and verify that the filter is gone. Enabling EQ and then Air should recall Warm and Air 2. Stop the preview again.

In the dashboard, play the filtered demo on the default output with EQ and Film. Pin an independent player to a second output and check its [separate path](controls.md#when-the-output-changes). Break one return channel on the default. The default should fall back to direct while the pinned player retains EQ. Use **Retry session** and wait until the default has both verified channels again. Check that a failed restart restores the prior selection, then close the second player. Only its line should disappear.
