<h1 align="center"><img src="docs/otofex-banner.svg" alt="Otofex" width="100%"></h1>

<p align="center"><b>A system-wide equalizer for Linux. EQ, treble repair and up to 192 kHz output, for every app.</b><br>Stop worrying about the source. The treble repair is optional and made for low-bitrate audio. Everything runs offline.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0b76b8" alt="License: MIT"></a>
  <a href="https://github.com/rexllz/otofex/releases/tag/v0.4.3"><img src="https://img.shields.io/badge/release-v0.4.3-2f8f5b" alt="Release 0.4.3"></a>
  <a href="#quick-start"><img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20PipeWire-3d6f86" alt="Platform: Linux with PipeWire"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/language-Rust-c2562d" alt="Written in Rust"></a>
</p>

<p align="center">
  <a href="README.zh.md">简体中文</a> ·
  <a href="https://rexllz.github.io/otofex/?lang=en">Listen in your browser</a> ·
  <a href="#quick-start">Install</a> ·
  <a href="docs/controls.md">Controls</a> ·
  <a href="docs/adaptive.md">Measurements</a>
</p>

## What is Otofex?

Otofex is one equalizer for everything your Linux desktop plays. Tune games, music and video from a local dashboard and keep your usual headphones selected.

- **One EQ across apps.** Choose from nine presets or adjust five bands. Presets blend over 20 ms while you listen, and EQ adds no buffering.
- **It looks up your headphones.** Otofex compares the name of the connected device with about 6,000 [AutoEq](data/README.md) entries stored on your computer and applies a gentle correction for the model. A `WH-1000XM5` is found by its Bluetooth name. A DAC cannot tell which headphones are plugged in, so choose a preset there. Your own curve always wins.
- **Optional treble enhancement.** Select **Air**, **Air+** or **Film** when compressed audio sounds dull. Select it again to turn it off and keep your EQ.
- **High rates for a wired DAC.** Turn on **High rates**, and Otofex asks for the highest rate the device offers: 192, 176.4, 96 or 88.2 kHz. EQ and Air+ run at that rate too. The system can decline, Bluetooth keeps its own rate, and a higher rate alone does not add detail.
- **A badge and panel in the top bar.** With [Noctalia](#in-the-top-bar) you see what the sound is going through at this moment and change it in one click.
- **Off until you turn it on.** A new installation leaves processing and login startup off. Everything runs on your CPU, with no account, GPU or microphone access.

Otofex was previously called Hi-Fi Curve. Existing installations keep their settings. The commands are still `hifi-curve` and `hifi-control`, and downloads keep the `hifi-curve` prefix.

## Hear it first

- **[Five-second examples](https://rexllz.github.io/otofex/?lang=en)** compare compressed audio, Air+ and the original at matched loudness. You can also try all nine EQ presets.
- **[The listening room](https://rexllz.github.io/otofex/listening-room.html?lang=en)** plays your own files offline, with six blind rounds or a 12-trial ABX test.

<p align="center">
  <a href="docs/controls.md"><img src="docs/control.png" alt="Otofex dashboard with the current output, the Air, Air+ and Film buttons, EQ and High rates switches, a collapsed Demo section and the five-band equalizer" width="680"></a>
</p>

## In the top bar

With [Noctalia](docs/controls.md#noctalia-and-niri), a badge beside the volume shows what is running now, not just what you switched on. Click it for the same controls and the actual output rate.

| Badge | What you hear |
| --- | --- |
| `EQ+A2` | Equalizer and Air+ are both working |
| `EQ` | Only the equalizer. Air+ is off or waiting |
| `Direct` | Nothing in between, as in a headset call |
| `!` at the end | The boost was too strong and the peak guard stepped in |

Add `--noctalia` when you install to get the panel. The badge takes [a few lines in your bar configuration](docs/controls.md#read-the-top-bar-at-a-glance).

<p align="center">
  <a href="docs/controls.md#noctalia-and-niri"><img src="docs/panel.png" alt="Otofex badge in the Noctalia bar and its panel, with the output device at 48 kHz, Air+ selected and EQ on" width="360"></a>
</p>

Also: **Auto setup** turns on EQ, Air+ and high rates in one click, a dashed line [previews a curve](docs/controls.md#session-equalizer) before you apply it, calls and surround outputs stay untouched, a peak guard catches too much boost, it can [start at login](docs/controls.md#start-on-login), and a source build [runs without installing](docs/controls.md#foreground-playback).

## Quick start

Use a Linux desktop with PipeWire, WirePlumber 0.5 or newer, stereo output, systemd user services, `wpctl` and `xdg-open`. Installation writes to your user directories.

**Linux x86-64 with glibc 2.39 or newer**, such as Debian 13, Ubuntu 26.04, Fedora 43 and Arch · [Download the 0.4.3 bundle](https://github.com/rexllz/otofex/releases/download/v0.4.3/hifi-curve-0.4.3-linux-x86_64.tar.gz), [verify it](docs/controls.md#prebuilt-bundle), then run these commands from the download folder as your normal user.

```sh
tar -xzf hifi-curve-0.4.3-linux-x86_64.tar.gz &&
./hifi-curve-0.4.3-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

Unsure about the versions? Run `getconf GNU_LIBC_VERSION` and `wireplumber --version`. Ubuntu 24.04 has WirePlumber 0.4, so Otofex cannot run there. For other Linux systems, [build from source](#build-from-source).

**Upgrading?** Close earlier dashboards first. If you use the Noctalia panel, add `--noctalia` after `--prebuilt` to update it too. A running filter needs a [reload](docs/controls.md#source-and-upgrades).

1. Play something familiar at a comfortable volume. Check that **Default output** shows your headphones.
2. Turn on **EQ** to use a matching headphone profile or a gentle default. Try **Warm** for more bass. **Flat** sets all five bands to zero.
3. Select **Air+**, then open **Demo** and press **Play 10 kHz cut** to compare the same passage from the start. If voices sound sharp, turn it off and keep EQ.

**To return to direct playback**, switch both effects off or run `~/.local/bin/hifi-control off`. **To remove Otofex**, run `./install.sh --uninstall` in the unpacked folder or the checkout. Your settings stay. See [what it removes](docs/controls.md#remove-the-integration).

## Which mode to use

| For | Start with | Added buffering at 48 kHz |
| --- | --- | ---: |
| Calls or unmodified playback | Both off | 0 ms |
| Changing tone, or games where timing matters | EQ only | 0 ms |
| Low-bitrate MP3 or AAC that sounds dull | Air+ or Air, with EQ if desired | 5 ms |
| Comparing films and albums | [Film](https://rexllz.github.io/otofex/listening-room.html?lang=en&compare=film) | 90.33 ms |

Film delays all filtered playback. Switch back to Air+ if sound and picture drift apart. PipeWire 1.6 tells players about the delay. Older versions, such as 1.4 in Debian 13 and Fedora 43, do not. Enhancement waits when several streams overlap or the route is uncertain, while EQ continues. Headset call outputs play directly.

**Air+ helps some recordings and not others.** It estimates missing treble and cannot recover the original. In a [test of 855 damaged versions](docs/adaptive.md#final-87-recording-check) of 57 recordings, the 12–20 kHz error changed by these averages. Positive values are closer to the original.

| MP3 64 kb/s | AAC 96 kb/s | AAC 160 kb/s | Opus 96 kb/s |
| ---: | ---: | ---: | ---: |
| +9.48 points | +3.53 points | −0.25 points | −0.04 points |

For streams near the last two, EQ alone is usually enough.

## Models and engine

- **Small models trained for treble.** Air+ uses one network and Film adds a second, each with 295,384 parameters and 1.2 MB. Both were trained from scratch on 202 CC0 recordings, by comparing damaged versions with the original. The weights are MIT, and the [model card](model/adaptive/README.md) lists the recordings and the limits.
- **Rust, with time to spare.** At 48 kHz, a block of 128 samples has to be ready within 2.67 ms. EQ and Film together take 0.03 ms on average and took 0.21 ms at worst on a Ryzen 9 9955HX ([raw data](docs/results/adaptive/film-cpu.csv)). While it plays, the audio code [requests no memory, takes no locks and opens no files](docs/design.md#audio-thread-constraints).
- **Separate from your apps.** Each output has its own process. The network sees a 48 kHz copy, and the original keeps its full rate.

### Arch Linux package

To let pacman manage Otofex, build a package:

```sh
sudo pacman -S --needed git base-devel
git clone --depth 1 https://github.com/rexllz/otofex.git
cd otofex/packaging/arch
makepkg -si
```

Then run `hifi-control web`. [The recipe](packaging/arch/PKGBUILD) compiles the released version as your user, runs its tests and then asks for your password to install it.
If you used `./install.sh` before, run `./install.sh --uninstall` first. The package has no Noctalia panel, so use the bundle above if you want that. To remove the package, run `hifi-control off` and `sudo pacman -R otofex`.

<a id="build-and-try"></a>

## Build from source

Use a current stable Rust toolchain, Git, pkg-config, libclang and the PipeWire and SPA development headers. Your desktop needs PipeWire filter-chain and LADSPA support plus WirePlumber smart filters.

- **Debian and Ubuntu** packages include `pkg-config`, `libclang-dev`, `libpipewire-0.3-dev` and `libspa-0.2-dev`.
- **Arch** packages include `pkgconf`, `clang` and `pipewire`.

```sh
git clone --depth 1 https://github.com/rexllz/otofex.git &&
cd otofex &&
./install.sh &&
~/.local/bin/hifi-control web
```

Prefer to try the engine without installing? Follow [foreground playback](docs/controls.md#foreground-playback) and stop with **Ctrl+C**.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No change | Run `~/.local/bin/hifi-curve status` during playback. Exclusive audio and streams pinned directly to hardware can bypass the filter. |
| Air is waiting | Play one stereo source. Air waits on mixed or uncertain routes. EQ can continue. |
| Bluetooth sounds muffled | Check for a [hands-free call profile](docs/controls.md#when-bluetooth-sounds-like-a-phone-call). Switch back to stereo after the call. |
| A peak warning (`!`) appears | Lower boosted EQ bands or try **Flat**. |
| You still see a separate Air switch | That is the 0.4.0 panel. [Upgrade the dashboard and panel](docs/controls.md#source-and-upgrades), then reopen it. |

## Documentation and license

[Controls, shortcuts and removal](docs/controls.md) · [Noctalia and Niri](docs/controls.md#noctalia-and-niri) · [Measurements and limits](docs/adaptive.md) · [System tests](docs/integration.md) · [Offline player](docs/browser.md) · [Training](training/README.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md)

Copyright (c) 2026 rexllz. The code and original [model weights](model/README.md) use the [MIT license](LICENSE). See the [third-party notices](THIRD_PARTY.txt), [AutoEq terms](data/AutoEq-LICENSE.txt) and [demo credits](control/assets/README.md).

If you build on it, please credit it with a link:

```md
Based on [Otofex](https://github.com/rexllz/otofex) by rexllz
```
