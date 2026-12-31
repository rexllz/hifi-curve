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
  <a href="#why-otofex"><img src="https://img.shields.io/badge/runtime-100%25%20local%20CPU-2c5f5d.svg" alt="100% Local CPU"></a>
  <a href="https://rexllz.github.io/hifi-curve/?lang=en"><img src="https://img.shields.io/badge/demo-try%20in%20browser-0f9d76.svg" alt="Try in Browser"></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh.md">简体中文</a> · <a href="https://rexllz.github.io/hifi-curve/?lang=en"><strong>Listen in Browser ↗</strong></a> · <a href="https://rexllz.github.io/hifi-curve/listening-room.html?lang=en">Blind Listening Room ↗</a> · <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0">Download 0.4.0 ↓</a>
</p>

---

## What is Otofex?

**Otofex** *(formerly Hi-Fi Curve)* is a free, open-source audio upgrade for Linux that makes everyday music, web video, movies and games sound clearer and fuller on the headphones you already own — **no lossless file hunting, no subscription, and no complex audio setup.**

Most streaming music, YouTube videos and movies are compressed for bandwidth, often leaving the top end dull and flat. Instead of asking you to hunt down huge FLAC libraries, buy expensive desk hardware, or fiddle with dozens of cryptic sliders, Otofex gives you **two clear switches** in one local dashboard:

- **EQ** — Automatically matches popular headphones via a built-in [AutoEq](data/README.md) database, or lets you pick from 9 effortless presets (*Warm*, *Vocal*, *Dialogue*, *Bass boost*, *Soft treble*, and more) that blend live in 20 ms with zero delay.
- **Air 2** — Listens in real time for missing upper treble and gently restores crispness and air with just **5 ms** of delay — and automatically steps aside when a track already sounds clean or you join a call.

---

## Why Otofex?

- **Skip the lossless hunt** — Enjoy clearer, livelier sound directly from the everyday streams, videos, games and playlists you already listen to.
- **Use your current headphones** — Built-in AutoEq matching and 9 hand-tuned presets upgrade the headphones or speakers already on your desk.
- **One dashboard for every app** — Works across browsers, music players, movies and games while keeping your normal headphones selected in your OS.
- **Zero-delay live tone switching** — Switch presets right in the middle of a song or movie: EQ crossfades smoothly in 20 ms with no pops, no reconnects and no added buffering.
- **Smart enough to stay out of the way** — Automatically pauses treble synthesis on voice calls, Bluetooth headset mic mode, surround sound, or overlapping apps, and shows you the live status honestly.
- **100% local, private & free forever** — Runs quietly on your regular CPU with embedded models. No GPU, no account, no cloud upload, no microphone access and instant one-click off.

### How Otofex compares

| What matters day to day | Hunting Lossless + Gear | Complex EQ Plugins | **Otofex** |
| --- | --- | --- | --- |
| Works with YouTube, Spotify & everyday streams | Needs lossless files or higher tiers | Tone only — cannot restore cut treble | **Yes — EQ tone + Air 2 treble recovery** |
| Ease of use for non-engineers | Expensive gear & library upkeep | Dozens of cryptic knobs & graphs | **Two switches, 9 presets & AutoEq matching** |
| Safe during calls, games & overlapping apps | Manual switching | Always-on effects can hurt speech or add lag | **Auto-holds safely with live transparent badge** |
| Switching tone mid-movie or mid-game | N/A | Often pops or briefly interrupts sound | **Smooth 20 ms live blend, 0 ms extra delay** |
| Privacy, hardware & price | Hardware + monthly subscriptions | Mixed; some paid or cloud-linked | **Free (MIT), local CPU, zero cloud or GPU** |

---

## Hear it before you install

Try Otofex right in your browser — no download required, works on phones and desktop:

- **[5-second real-world A/B/C demo](https://rexllz.github.io/hifi-curve/?lang=en)** — Hear the same clip through real MP3 64 kb/s, AAC 96 kb/s, Opus 96 kb/s or a 10 kHz cut, with loudness strictly matched so louder never tricks your ears.
- **[Blind Listening Room](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en)** — Drop in any song you know by heart and test it offline with six blind preference rounds or a 12-trial ABX test.

<p align="center">
  <a href="docs/controls.md">
    <img src="docs/control.png" alt="Otofex local dashboard showing current headphones, live playback path, independent EQ and Air switches, demo buttons and five-band equalizer" width="680">
  </a>
</p>

---

## Pick your mode in one click

| Best for | Mode | Added delay (48 kHz) |
| --- | --- | ---: |
| Voice calls or untouched playback | Both switches off | 0 ms |
| Competitive gaming, instruments or pure tone | **EQ only** | 0 ms |
| Everyday music, web video & casual gaming | **EQ + Air 2** *(recommended)* | 5 ms |
| Relaxed album or movie comparison | Optional **[Film mode](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film)** | 90.33 ms |

> **Honest note on physics & Film:** Lost recording data cannot be recreated bit-for-bit; Air 2 makes a careful acoustic estimate that helps most on low-bitrate MP3/AAC and stays subtle on clean audio. Film adds a ~90 ms lookahead buffer across the filtered output, so switch back to Air 2 for games or if voices lag behind video. If vocals ever sound sharp on a track, switch Air off and keep your EQ. See [full measurements and failure cases](docs/adaptive.md).

---

## Quick start

Works on modern Linux desktops with PipeWire, WirePlumber, stereo output, systemd user services, `wpctl` and `xdg-open`. Runs on CPU — no GPU, account or model download required. *(Packages and binaries are currently distributed from this repository under the `hifi-curve` / `hifi-control` names.)*

**Linux x86-64 (glibc 2.43 or newer)** — [Download the 0.4.0 binary bundle](https://github.com/rexllz/hifi-curve/releases/download/v0.4.0/hifi-curve-0.4.0-linux-x86_64.tar.gz), [verify it](docs/controls.md#prebuilt-bundle), then run in your download folder as your normal user:

```sh
tar -xzf hifi-curve-0.4.0-linux-x86_64.tar.gz &&
./hifi-curve-0.4.0-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

Unsure about your glibc version? Run `getconf GNU_LIBC_VERSION`. For other Linux distributions, [build from source](#build-from-source).

### First 60 seconds

1. Play a familiar song or video at a comfortable volume. A fresh install starts with both switches off and login startup disabled.
2. Turn on **EQ** to apply an automatic [AutoEq](data/README.md) match or try presets like **Warm**, **Vocal** or **Dialogue** (**Flat** zeroes all five bands).
3. Turn on **Air 2** to restore subtle missing treble, or click **Play 10 kHz cut** twice in the dashboard to compare immediately.
4. **Return to direct playback anytime** by turning both switches off or running:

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

Want to try the engine without installing? See [foreground playback](docs/controls.md#foreground-playback) and stop anytime with `Ctrl+C`.

---

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No audible change | Run `~/.local/bin/hifi-curve status` during playback. Exclusive hardware streams or manually pinned outputs can bypass the filter. |
| Air says waiting | Play a single stereo source. Air automatically pauses on mixed streams, calls or uncertain routes while EQ continues. |
| Bluetooth sounds muffled | Check if the headset switched to a [hands-free call profile](docs/controls.md#when-bluetooth-sounds-like-a-phone-call). Switch back to stereo playback after the call. |
| Peak warning (`!`) appears | Lower boosted EQ bands or try **Flat**. The session EQ applies no fixed volume cut. |

---

## Documentation & license

- [Controls, shortcuts & removal](docs/controls.md) · [Noctalia & Niri integration](docs/controls.md#noctalia-and-niri)
- [Measurements, independent tests & limits](docs/adaptive.md) · [System integration tests](docs/integration.md)
- [Offline browser player](docs/browser.md) · [Model training](training/README.md) · [Security & privacy](SECURITY.md)

Licensed under [MIT](LICENSE) for the code and original [model weights](model/README.md). See [third-party notices](THIRD_PARTY.txt), [AutoEq terms](data/AutoEq-LICENSE.txt) and [demo audio credits](control/assets/README.md).
