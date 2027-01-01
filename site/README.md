# Otofex product page

[English](https://rexllz.github.io/otofex/?lang=en) · [中文](https://rexllz.github.io/otofex/?lang=zh)

Build the single-file offline Otofex showcase page on Linux from the repository root. Packaging requires FFmpeg with libmp3lame, AAC and libopus. The built page needs only a browser. The [Rust packager](../examples/guide.rs) embeds the audio, plots, [dashboard](../docs/control.png) and [panel](../docs/panel.png) screenshots, CSS, script, logo, example routing decisions and the headphone matches of four example devices. Opening the source template directly omits the generated sections.

```sh
cargo test --release --locked --features neural --example guide
cargo build --release --locked --features neural --example guide
mkdir -p dist
target/release/examples/guide dist/index.html
```

The first five seconds of the [desktop loop](../control/assets/README.md) have the same signal on the left and right. Use them for tone comparisons. Use your own stereo recording for imaging. The packager encodes the local PCM once at MP3 64 kb/s, AAC 96 kb/s and Opus 96 kb/s and decodes each version to 48 kHz, two-channel signed 16-bit PCM. The fourth case uses the desktop 97-tap 10 kHz filter. Different encoder builds can change the exact samples and activity. No network is used by the packager. Each B example uses the installed model through a simulated single wired stereo route with EQ off. The packager removes its 240-frame delay, fades the last 10 ms, matches integrated loudness without boosting, and verifies true peaks below −0.99 dBTP after 16-bit quantization. Equal channels and duplicate renders share storage. The activity percentage counts 2.5 ms hops where Air+ (the Air 2 model) reported active synthesis. The equality label requires sample-for-sample equality before matching. Each chart uses the actual packed samples in 480-sample Hann windows with 50% overlap. It sums power across time and both channels, in 100 Hz bins relative to a shared peak.

The headphone examples run the desktop lookup on four device names, one of them without a match. The High rates switch shows the USB DAC route with Air+.

The route explorer covers 14 example scenes. Its three buttons work like the dashboard. Select Air (Classic), Air+ (Air 2) or Film. Press the selected button again to leave only EQ or return to direct playback. Try a virtual mixer or an unknown source with EQ on. The enhancement waits while EQ continues. With 44.1 kHz music and High rates off, Air skips synthesis and Air+ uses the rate bridge. Choose the game and Film to check the delay reminder. The strong EQ example models a recent guard event. The exclamation mark clears here when EQ is switched off. All these notices come from the desktop presenter. The dedicated [Film comparison](https://rexllz.github.io/otofex/listening-room.html?lang=en&compare=film) changes the player in the listening room. The comparison at the top always uses Air+. Rust computes the badge, clock, processing delay and decision with the desktop policy. The controls on this page have no connection to a real audio session. No application-specific detection is involved.

The EQ explorer uses the same five-second reference with Air off. Rust measures a 2,048-sample response for each desktop preset at 48 kHz, checks the following 2,048 samples for decay, and matches integrated loudness across all ten choices including the original. The target keeps estimated true peaks at or below −1 dBTP. The browser applies that response with [offline rendering](https://developer.mozilla.org/en-US/docs/Web/API/OfflineAudioContext) and [normalization disabled](https://developer.mozilla.org/en-US/docs/Web/API/ConvolverNode/normalize). Flat reuses the original buffer. Selecting a preset while B is playing restarts B at zero. Other changes to the preset list are silent. Both players share one output gain and one stop action.

Check both languages at desktop and phone widths. Test A, B and C, rapid replay at zero, changing volume, Stop, an unavailable audio device, all scenario switches, the preset list and screenshot zoom. For a complete static site, put the generated index alongside the [listening room](../docs/browser.md#reproduce), `.nojekyll`, license, icon and [link preview](preview.png) in the Pages branch. Never put private files, profiles, build logs or session exports in the published output.

## Reference browser playback

On the reference build, Air 2 reported active synthesis in 73.1% of analysis hops for the MP3 version, 52.0% for AAC and 69.7% for the 10 kHz cutoff. The Opus example stayed identical to the input. These figures apply only to this excerpt. They say nothing about gain, audibility or other recordings.

In a private Firefox and PipeWire session we played all eight A/B stimuli and their common reference at the default 35% page level. We routed only the virtual output's stereo monitor to a test sink. After time alignment, every capture matched the expected scaled PCM with relative RMS error below −140 dB. This checks packaging, channel decoding, delivery and level. Physical listening and speaker response remain unmeasured.

[![Guide with measured MP3 example and comparison controls](../docs/guide.png)](https://rexllz.github.io/otofex/?lang=en)

[![Game example in Chinese showing active EQ and the Film buffering delay](../docs/guide-film.png)](https://rexllz.github.io/otofex/?lang=zh#route)

[![A simulated peak guard warning after a strong EQ boost](../docs/guide-peak.png)](https://rexllz.github.io/otofex/?lang=zh#route)

For the EQ comparison we captured the two 48 kHz channels of the playback buffers before gain in Firefox and compared each one with a direct pass through the desktop Rust equalizer. Flat was identical. The eight other presets matched within −134 dB relative RMS over 240,000 frames each. This comparison covers the preview and its filters. The system mixer and the physical device are downstream.

[![Listening to the Default EQ with five settings and nine selectable presets](../docs/guide-tone.png)](https://rexllz.github.io/otofex/?lang=zh#tone)
