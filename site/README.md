# Product guide

[English](https://rexllz.github.io/hifi-curve/?lang=en) · [中文](https://rexllz.github.io/hifi-curve/?lang=zh)

Build a single offline page on Linux from the repository root. The [Rust packager](../examples/guide.rs) embeds the audio, plots, [dashboard screenshot](../docs/control.png), CSS, script and example routing decisions. Opening the source template directly omits the generated sections.

```sh
cargo test --release --locked --features neural --example guide
cargo build --release --locked --features neural --example guide
mkdir -p dist
target/release/examples/guide dist/index.html
```

The first five seconds of the [desktop loop](../control/assets/README.md) have the same signal on the left and right. Use them for tone comparisons. Use your own stereo recording for imaging. The artificial cutoff is the desktop 97-tap 10 kHz filter. Each B example uses the installed model through a simulated single wired stereo route with EQ off. The packager removes its 240-frame delay, fades the last 10 ms, matches integrated loudness without boosting, and verifies true peaks below −0.99 dBTP after 16-bit quantization. Each chart uses the actual packed samples in 480-sample Hann windows with 50% overlap. It sums power across time and both channels, in 100 Hz bins relative to a shared peak.

The route explorer uses example inputs and signal conditions. Rust computes the badge, clock, processing delay and decision with the desktop policy. The controls on this page have no connection to a real audio session. The EQ explorer reads the session presets. No application-specific detection is involved.

Check both languages at desktop and phone widths. Test A, B and C, rapid replay at zero, changing volume, Stop, an unavailable audio device, all scenario switches, the preset list and screenshot zoom. For a complete static site, put the generated index alongside the [two listening pages](../docs/browser.md#reproduce), `.nojekyll`, license and icon in the Pages branch. Never put private files, profiles, build logs or session exports in the published output.
