<p align="center">
  <a href="https://rexllz.github.io/hifi-curve/?lang=en">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/otofex-banner-dark.svg">
      <source media="(prefers-color-scheme: light)" srcset="docs/otofex-banner-light.svg">
      <img alt="Otofex" src="docs/otofex-banner-light.svg" width="560">
    </picture>
  </a>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-149674.svg" alt="MIT License"></a>
  <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0"><img src="https://img.shields.io/badge/release-v0.4.0-e09b3d.svg" alt="Release v0.4.0"></a>
  <a href="#quick-start"><img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20PipeWire-3b7ea1.svg" alt="Linux PipeWire"></a>
  <a href="#what-is-otofex"><img src="https://img.shields.io/badge/runtime-100%25%20local%20CPU-2c5f5d.svg" alt="100% Local CPU"></a>
  <a href="https://rexllz.github.io/hifi-curve/?lang=en"><img src="https://img.shields.io/badge/demo-try%20in%20browser-0f9d76.svg" alt="Try in Browser"></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh.md">简体中文</a> · <a href="https://rexllz.github.io/hifi-curve/?lang=en"><strong>Listen in Browser ↗</strong></a> · <a href="https://rexllz.github.io/hifi-curve/listening-room.html?lang=en">Blind Listening Room ↗</a> · <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0">Download 0.4.0 ↓</a>
</p>

---

## What is Otofex?

**Otofex** *(currently packaged under `hifi-curve`)* is one local Linux dashboard for tuning everything your computer plays — games, browsers, movies and music — while keeping your usual headphones selected.

- **Zero-delay live EQ across every app** — Includes a local [AutoEq](data/README.md) headphone database, 9 presets (*Default*, *Flat*, *Warm*, *Vocal*, *Dialogue*, *Bass boost*, *Soft treble*, *V-shape*, *Open-ear*) and five sliders. Preset switches blend smoothly over **20 ms** with **0 ms** added delay and zero reconnects.
- **Optional Air / Air+ / Film treble recovery** — Select **Air** (Classic, 5 ms), **Air+** (Air 2, 5 ms) or optional **Film** (90.33 ms) in one click, or click the active mode again to turn it off. Helps most on **low-bitrate MP3 and some AAC**; clean streams like AAC 160 or Opus 96 are largely left alone.
- **Off by default, smartly restrained & 100% local** — Fresh installs start with processing and login startup off. Runs locally on CPU with no GPU, no cloud and no microphone access, automatically pausing treble synthesis on calls, Bluetooth headset mode, surround sound or overlapping apps.

### How Otofex compares

| Day-to-day need | **Otofex (Free · MIT)** | Per-app EQs | Complex EQ racks |
| --- | --- | --- | --- |
| Tune every app at once | **One panel for all apps; keep your usual headphones; 20 ms live blend, 0 ms delay** | Fragmented; many games & browsers have no EQ | Manual routing & dozens of knobs; switches can pop |
| Low-bitrate MP3 & AAC | **Optional Air / Air+ (5 ms) helps most on low-bitrate MP3/AAC; leaves clean Opus/AAC 160 largely alone** | Cannot restore cut-off treble | Fixed exciters can make clean tracks harsh |
| Calls, games & mixes | **Auto-holds Air while keeping 0 ms EQ; bypasses calls & surround with a live badge** | Manual toggling | Often stays forced on during calls or games |
| Privacy & control | **Off by default, 100% local CPU, zero cloud, 1-click return to direct playback** | Varies by app | Some require paid licenses or heavy background chains |

---

## Hear it before you install

Try Otofex in your browser first — no install needed:

- **[5-second real-world A/B/C demo](https://rexllz.github.io/hifi-curve/?lang=en)** — Compare real MP3 64 kb/s, AAC 96 kb/s, Opus 96 kb/s and a 10 kHz cut with loudness strictly matched (notice Opus 96 kb/s stays at 0% activity).
- **[Blind Listening Room](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en)** — Load your own song offline for six blind preference rounds or a 12-trial ABX test.

<p align="center">
  <a href="docs/controls.md">
    <img src="docs/control.png" alt="Local desktop dashboard showing the current output, Air / Air+ / Film selector, EQ and High rates switches, expandable Demo controls and five-band equalizer" width="680">
  </a>
</p>

*Screenshot from the current desktop dashboard (still titled Hi-Fi Curve until the rename release).*

---

## Modes at a glance

| Use | Setting | Added delay (48 kHz) |
| --- | --- | ---: |
| Calls or unmodified playback | All off *(default on fresh install)* | 0 ms |
| Competitive games, instruments or clean streams | **EQ only** | 0 ms |
| Everyday playback & low-bitrate MP3/AAC | **EQ + Air+** *(or **Air**)* | 5 ms |
| Relaxed album or movie comparison | Optional **[Film](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film)** | 90.33 ms |

> **Honest note on measurements & limits:** In an independent 855-clip spectral error test (57 treble-bearing recordings × 15 damaged versions), Air+ reduced 12–20 kHz error most on **MP3 64 kb/s (+9.48 pp)** and **AAC 96 kb/s (+3.53 pp)**, while **AAC 160 kb/s (−0.25 pp)** and **Opus 96 kb/s (−0.04 pp)** saw essentially no gain. Film buffers all filtered apps by ~90 ms — return to Air, Air+ or EQ alone for games and check lip sync on video. If vocals ever sound sharp, turn Air off and keep your EQ. See [full measurements and failure cases](docs/adaptive.md).

---

## Quick start

Works on Linux desktops with PipeWire, WirePlumber, stereo output, systemd user services, `wpctl` and `xdg-open`. Runs on CPU — no GPU, account or model download required. *(Installers and CLI names remain `hifi-curve` / `hifi-control` until the rename release.)*

**Linux x86-64 (glibc 2.43+)** — [Download the 0.4.0 binary bundle](https://github.com/rexllz/hifi-curve/releases/download/v0.4.0/hifi-curve-0.4.0-linux-x86_64.tar.gz), [verify it](docs/controls.md#prebuilt-bundle), then run in your download folder as your normal user:

```sh
tar -xzf hifi-curve-0.4.0-linux-x86_64.tar.gz &&
./hifi-curve-0.4.0-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

Unsure about glibc? Run `getconf GNU_LIBC_VERSION`. For other distros, [build from source](#build-from-source).

1. Start familiar audio with your usual headphones selected (a fresh install leaves processing and login startup off).
2. Switch on **EQ** to use an automatic [AutoEq](data/README.md) match or try presets like **Warm**, **Vocal** or **Dialogue** (**Flat** zeroes all five bands).
3. Click **Air**, **Air+** or **Film** if you want treble restoration on low-bitrate sources (click the active button again to turn it off), or expand **Demo** in the dashboard to test immediately.
4. **Return to direct playback anytime** by turning effects off in the dashboard or running:

```sh
~/.local/bin/hifi-control off
```

---

## Build from source

Requires a current stable Rust toolchain, Git, `pkg-config`, `libclang`, PipeWire and SPA development headers, plus PipeWire `filter-chain`/LADSPA support and WirePlumber smart filters.

- **Debian / Ubuntu:** `pkg-config libclang-dev libpipewire-0.3-dev libspa-0.2-dev`
- **Arch / CachyOS:** `pkgconf clang pipewire`

```sh
git clone --depth 1 https://github.com/rexllz/hifi-curve.git &&
cd hifi-curve &&
./install.sh &&
~/.local/bin/hifi-control web
```

Want to try without installing? See [foreground playback](docs/controls.md#foreground-playback) and stop with `Ctrl+C`.

---

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No audible change | Run `~/.local/bin/hifi-curve status` during playback. Exclusive hardware streams or manually pinned outputs can bypass the filter. |
| Air says waiting | Play one stereo source. Air automatically pauses on mixed streams, calls or uncertain routes while EQ continues. |
| Bluetooth sounds muffled | Check for a [hands-free call profile](docs/controls.md#when-bluetooth-sounds-like-a-phone-call). Switch back to stereo after the call. |
| Peak warning (`!`) appears | Lower boosted EQ bands or try **Flat**. Session EQ has no fixed volume cut. |

---

## Documentation & license

- [Controls, shortcuts & removal](docs/controls.md) · [Noctalia & Niri integration](docs/controls.md#noctalia-and-niri)
- [Measurements, tests & limits](docs/adaptive.md) · [System integration tests](docs/integration.md)
- [Offline browser player](docs/browser.md) · [Model training](training/README.md) · [Security & privacy](SECURITY.md)

Licensed under [MIT](LICENSE) for the code and original [model weights](model/README.md). See [third-party notices](THIRD_PARTY.txt), [AutoEq terms](data/AutoEq-LICENSE.txt) and [demo credits](control/assets/README.md).
