# Product guide

[English](https://rexllz.github.io/hifi-curve/?lang=en) · [中文](https://rexllz.github.io/hifi-curve/?lang=zh)

Build a single offline page on Linux from the repository root. Packaging requires FFmpeg with libmp3lame, AAC and libopus. The built page needs only a browser. The [Rust packager](../examples/guide.rs) embeds the audio, plots, [dashboard screenshot](../docs/control.png), CSS, script and example routing decisions. Opening the source template directly omits the generated sections.

```sh
cargo test --release --locked --features neural --example guide
cargo build --release --locked --features neural --example guide
mkdir -p dist
target/release/examples/guide dist/index.html
```

The first five seconds of the [desktop loop](../control/assets/README.md) have the same signal on the left and right. Use them for tone comparisons. Use your own stereo recording for imaging. The packager encodes the local PCM once at MP3 64 kb/s, AAC 96 kb/s and Opus 96 kb/s and decodes each version to 48 kHz, two-channel signed 16-bit PCM. The fourth case uses the desktop 97-tap 10 kHz filter. Different encoder builds can change the exact samples and activity. No network is used by the packager. Each B example uses the installed model through a simulated single wired stereo route with EQ off. The packager removes its 240-frame delay, fades the last 10 ms, matches integrated loudness without boosting, and verifies true peaks below −0.99 dBTP after 16-bit quantization. Equal channels and duplicate renders share storage. The activity percentage counts 2.5 ms hops where Air 2 reported active synthesis. The equality label requires sample-for-sample equality before matching. Each chart uses the actual packed samples in 480-sample Hann windows with 50% overlap. It sums power across time and both channels, in 100 Hz bins relative to a shared peak.

The route explorer uses 12 example inputs and signal conditions. Switch Film on with Air 2 active to check the longer delay. Turning Air 2 off clears Film. The dedicated [Film comparison](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) changes the player in the listening room. The five-second demo on this page always uses regular Air 2. Rust computes the badge, clock, processing delay and decision with the desktop policy. The controls on this page have no connection to a real audio session. The EQ explorer reads the session presets. No application-specific detection is involved.

Check both languages at desktop and phone widths. Test A, B and C, rapid replay at zero, changing volume, Stop, an unavailable audio device, all scenario switches, the preset list and screenshot zoom. For a complete static site, put the generated index alongside the [two listening pages](../docs/browser.md#reproduce), `.nojekyll`, license and icon in the Pages branch. Never put private files, profiles, build logs or session exports in the published output.

## Reference browser playback

On the reference build, Air 2 reported active synthesis in 73.1% of analysis hops for the MP3 version, 52.0% for AAC and 69.7% for the 10 kHz cutoff. The Opus example stayed identical to the input. These figures apply only to this excerpt. They say nothing about gain, audibility or other recordings.

In a private Firefox and PipeWire session we played all eight A/B stimuli and their common reference at the default 35% page level. We routed only the virtual output's stereo monitor to a test sink. After time alignment, every capture matched the expected scaled PCM with relative RMS error below −140 dB. This checks packaging, channel decoding, delivery and level. Physical listening and speaker response remain unmeasured.

[![Guide with measured MP3 example and comparison controls](../docs/guide.png)](https://rexllz.github.io/hifi-curve/?lang=en)

[![Route example in Chinese showing active EQ and Film with measured processing delay](../docs/guide-film.png)](https://rexllz.github.io/hifi-curve/?lang=zh#route)
