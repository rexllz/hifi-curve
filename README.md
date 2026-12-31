# Otofex

<img src="docs/logo.svg" width="64" height="64" align="right" alt="">

Tune games, music and video on your Linux desktop with a shared equalizer and optional treble enhancement. Keep your usual headphones selected.

Otofex was previously called Hi-Fi Curve. Existing installations keep their settings, the commands `hifi-curve` and `hifi-control`, and the `hifi-curve` download prefix.

[**Download 0.4.1 pre-release**](https://github.com/rexllz/otofex/releases/tag/v0.4.1) · [**Try it in your browser**](https://rexllz.github.io/otofex/?lang=en) · [**中文介绍与试听**](https://rexllz.github.io/otofex/?lang=zh)

## Quick start

Use a Linux desktop with PipeWire, WirePlumber, stereo output, systemd user services, `wpctl` and `xdg-open`. Installation writes to your user directories. A new installation leaves processing and login startup off. Playback runs on the CPU. No account, GPU or model download is required.

**Linux x86-64 with glibc 2.43 or newer** · [Download the binary bundle](https://github.com/rexllz/otofex/releases/download/v0.4.1/hifi-curve-0.4.1-linux-x86_64.tar.gz), [verify it](docs/controls.md#prebuilt-bundle), then run these commands from the download folder as your normal user. [See upgrade steps](docs/controls.md#source-and-upgrades) for a running filter or an existing Noctalia panel.

```sh
tar -xzf hifi-curve-0.4.1-linux-x86_64.tar.gz &&
./hifi-curve-0.4.1-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

Already using the top bar? Run `./hifi-curve-0.4.1-linux-x86_64/install.sh --prebuilt --noctalia` to update the panel too. Close earlier dashboards before upgrading. For other Linux systems, [build from source](#build-from-source). Unsure about glibc? Run `getconf GNU_LIBC_VERSION`.

## Hear the difference

1. Play something familiar at a comfortable volume. Check **Current path** for your headphones. A fresh installation starts with both effects off.
2. Turn on **EQ** to use a matching [AutoEq](data/README.md) profile or a gentle default. Try **Warm** for more bass. **Flat** sets all five bands to zero.
3. Select **Air** (Classic), **Air+** (Air 2) or **Film**. Open **Demo** and press **Play 10 kHz cut** to compare the same passage from the start. Click the selected mode again to switch it off while keeping EQ.

**Return to direct playback** by switching both effects off or running `~/.local/bin/hifi-control off`. Installation leaves login startup disabled on a new system.

[![Dashboard showing the current output, EQ and Air controls](docs/control.png)](docs/controls.md)

| For | Start with | Added processing delay at 48 kHz |
| --- | --- | ---: |
| Calls or unmodified playback | Both off | 0 ms |
| Changing tone | EQ only | 0 ms |
| Music, video and games | Air or Air+, with EQ if desired | 5 ms |
| Comparing movie soundtracks | Optional [Film comparison](https://rexllz.github.io/otofex/listening-room.html?lang=en&compare=film) | 90.33 ms |

Film adds delay across the whole filtered output. Switch back to Air+ if speech falls behind the picture. Air estimates missing detail and can make some recordings worse. A 192 kHz output still depends on the source, device and PipeWire.

<a id="build-and-try"></a>

## Build from source

Use a current stable Rust toolchain, Git, pkg-config, libclang and the PipeWire and SPA development headers. Your desktop needs PipeWire filter-chain and LADSPA support plus WirePlumber smart filters. On Debian-family systems the development packages include `pkg-config`, `libclang-dev`, `libpipewire-0.3-dev` and `libspa-0.2-dev`. On Arch use `pkgconf`, `clang` and `pipewire`.

```sh
git clone --depth 1 https://github.com/rexllz/otofex.git &&
cd otofex &&
./install.sh &&
~/.local/bin/hifi-control web
```

Prefer to try the engine without installing? Follow [foreground playback](docs/controls.md#foreground-playback) and stop with Ctrl+C.

## Troubleshooting

**Still seeing the old Air switch?** The 0.4.0 panel has a separate switch and mode picker. [Upgrade both the dashboard and panel](docs/controls.md#source-and-upgrades), then reopen the dashboard.

| Symptom | What to check |
| --- | --- |
| No change | Run `~/.local/bin/hifi-curve status` during playback. Exclusive audio and streams pinned directly to hardware can bypass the filter. |
| Air is waiting | Play one stereo source. Air waits on mixed or uncertain routes. EQ can continue. |
| Bluetooth sounds muffled | Check for a [headset call profile](docs/controls.md#when-bluetooth-sounds-like-a-phone-call). Return to stereo playback after the call. |
| A peak warning appears | Lower boosted bands or try Flat. The session EQ has no fixed volume cut. |

[Controls, shortcuts and removal](docs/controls.md) · [Noctalia and Niri](docs/controls.md#noctalia-and-niri) · [Measurements and limits](docs/adaptive.md) · [Training](training/README.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md)

[MIT](LICENSE) for the code and original [model weights](model/README.md). See [third-party notices](THIRD_PARTY.txt), [AutoEq terms](data/AutoEq-LICENSE.txt) and [demo credits](control/assets/README.md).
