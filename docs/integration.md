# Playback checks for the 0.4 development build

Run from the project root as a normal user. Use a local PipeWire and WirePlumber installation with filter-chain, pipewire-pulse, ALSA's PipeWire plugin, SDL2, D-Bus, Firefox, FFmpeg with AAC and libopus, aplay and PipeWire's command-line tools. The fixture launches a temporary session bus and a separate sound server with virtual outputs, sample-rate policy, loopback monitors and a fresh browser profile. Stop on a failed command. Never install the fixture configuration on a desktop.

```sh
cargo build --release --locked --features neural --workspace --lib --bins --example session --example bench
probe=target/release/examples/session
"$probe" --adaptive --controls
"$probe" --adaptive --media
"$probe" --adaptive --demo
"$probe" --autoeq
"$probe" --alsa --browser
"$probe" --browser --matrix
"$probe" --adaptive --browser --matrix
"$probe" --browser --routes-only --stress
```

## What to verify

- **Controls** compares JSON status with the bar command on the same graph. Exercise active synthesis, a second player, speech, mono, production audio, missing input and return channels, direct playback, EQ and a call layout. Change the default 36 times while reading 90 snapshots. A stale mute or volume request must leave the new output untouched.
- **HTML media** plays a local 96 kb/s AAC or Opus clip in Firefox. It compares normal routing with a filtered route. Change the default output three times. Stop and reattach the filter three times while playback continues. Removing the current device is a separate check. The browser may pause when a headset disappears. Compare with direct playback and check a fresh client on the surviving device. No command tries to resume the user's player.
- **Demo** checks both versions of the shared [CC0 clip](../control/assets/README.md) and automatic stop. **AutoEq** checks matching on hotplug, unknown devices and manual override.
- **ALSA** sends aplay through the PipeWire PCM plugin while Firefox is playing. Three stereo taps check both channels on input, return and output. A monitor of the filter must leave the playback route intact. An application holding an exclusive ALSA hardware device bypasses this test.
- **Matrix** measures timing and channel integrity across rates and quantum sizes. The browser and SDL exercise both PulseAudio compatibility and native PipeWire. The ordinary run includes negative tests for competing sessions, missing devices, forced controller termination and a killed worker. The Adaptive run checks mixed inputs, wireless limits, live changes in PCM rates and the separate 48 kHz model path. The high-rate pass checks a native 39 kHz test tone at 192 kHz.

## Sustained playback

```sh
"$probe" --adaptive --live-soak 12
"$probe" --adaptive --live-soak 600 --high-rate
"$probe" --adaptive --soak 600 eq-air --browser
```

The first two stream a 10 kHz low-pass copy of the demo at 48 kHz. The probe waits for verified synthesis, samples route and activity about once per second, and checks the profiler's graph error counts. The third runs two independent clients. Air 2 holds synthesis during a mix. The fixture checks tone placement at both ends of this run. A sampled activity count is not the percentage of audio changed.

## Interpretation

A 48 kHz input or a 192 kHz virtual output describes PCM clocks in the graph. These tests do not identify the original compressed file, verify a DAC display or measure headphones, Bluetooth transport, acoustic delay or quality preference. A game may use a different API, layout or policy. Use the optional [Wine probe](results.md#additional-compatibility-probes) with an isolated, trusted runtime for additional coverage.

WirePlumber 0.5.21 sometimes logs a `wp_properties_get` assertion with a null properties object when a smart-filter override and its node disappear, particularly during forced unplug and process termination. In the virtual fixture playback recovered. Ordinary filter removal in the media test kept Firefox playing. Completely removing the selected virtual device paused Firefox both directly and with Hi-Fi Curve. Press Play again after checking the new destination. A later playback stream must work without restarting WirePlumber.
