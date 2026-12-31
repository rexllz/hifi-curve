<img src="docs/logo.svg" width="64" height="64" align="right" alt="">

# Hi-Fi Curve

A system-wide equalizer and optional treble enhancer for Linux. Keep your usual headphones selected. Adjust the sound of a game, browser or music player from one local dashboard.

[**Download 0.4.0**](https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0) · [**Try it in your browser**](https://rexllz.github.io/hifi-curve/?lang=en) · [**中文介绍与试听**](https://rexllz.github.io/hifi-curve/?lang=zh)

## Quick start

Use a Linux desktop with PipeWire, WirePlumber, stereo output, systemd user services, `wpctl` and `xdg-open`. Playback runs on the CPU. No account, GPU or model download is required.

**Linux x86-64 with glibc 2.43 or newer** · [Download the binary bundle](https://github.com/rexllz/hifi-curve/releases/download/v0.4.0/hifi-curve-0.4.0-linux-x86_64.tar.gz), [verify it](docs/controls.md#prebuilt-bundle), then run these commands from the download folder as your normal user.

```sh
tar -xzf hifi-curve-0.4.0-linux-x86_64.tar.gz &&
./hifi-curve-0.4.0-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

For other Linux systems, [build from source](#build-and-try). Unsure about glibc? Run `getconf GNU_LIBC_VERSION`.

## Hear the difference

1. Play something familiar at a comfortable volume. Check **Current path** for your headphones. A fresh installation starts with both effects off.
2. Turn on **EQ** to use a matching [AutoEq](data/README.md) profile or a gentle default. Try **Warm** for more bass. **Flat** sets all five bands to zero.
3. Turn on **Air 2** to try restoring missing treble. Press **Play 10 kHz cut** twice to hear the same passage from the start. Turn Air off if voices sound sharp.

**Return to direct playback** by switching both effects off or running `~/.local/bin/hifi-control off`. Installation leaves login startup disabled on a new system.

[![Dashboard showing the current output, EQ and Air controls](docs/control.png)](docs/controls.md)

| For | Start with | Added processing delay at 48 kHz |
| --- | --- | ---: |
| Calls or unmodified playback | Both off | 0 ms |
| Changing tone | EQ only | 0 ms |
| Music, video and games | Air 2, with EQ if desired | 5 ms |
| Comparing movie soundtracks | Optional [Film comparison](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) | 90.33 ms |

Film adds delay across the whole filtered output. Switch back to Air 2 if speech falls behind the picture. Air estimates missing detail and can make some recordings worse. A 192 kHz output still depends on the source, device and PipeWire.

## Build and try

Use a current stable Rust toolchain, Git, pkg-config, libclang and the PipeWire and SPA development headers. Your desktop needs PipeWire filter-chain and LADSPA support plus WirePlumber smart filters. On Debian-family systems the development packages include `pkg-config`, `libclang-dev`, `libpipewire-0.3-dev` and `libspa-0.2-dev`. On Arch use `pkgconf`, `clang` and `pipewire`.

```sh
git clone --depth 1 https://github.com/rexllz/hifi-curve.git &&
cd hifi-curve &&
./install.sh &&
~/.local/bin/hifi-control web
```

Prefer to try the engine without installing? Follow [foreground playback](docs/controls.md#foreground-playback) and stop with Ctrl+C.

## Troubleshooting

**Different controls after building from source?** The [current dashboard and panel](docs/controls.md) combine the Air switch and mode picker. Select **Air** (Classic), **Air+** (Air 2) or **Film**. Select the highlighted button again to turn off enhancement and keep your EQ setting. Expand **Demo** for playback.

| Symptom | What to check |
| --- | --- |
| No change | Run `~/.local/bin/hifi-curve status` during playback. Exclusive audio and streams pinned directly to hardware can bypass the filter. |
| Air is waiting | Play one stereo source. Air waits on mixed or uncertain routes. EQ can continue. |
| Bluetooth sounds muffled | Check for a [headset call profile](docs/controls.md#when-bluetooth-sounds-like-a-phone-call). Return to stereo playback after the call. |
| A peak warning appears | Lower boosted bands or try Flat. The session EQ has no fixed volume cut. |

[Controls, shortcuts and removal](docs/controls.md) · [Noctalia and Niri](docs/controls.md#noctalia-and-niri) · [Measurements and limits](docs/adaptive.md) · [Training](training/README.md) · [Security](SECURITY.md)

[MIT](LICENSE) for the code and original [model weights](model/README.md). See [third-party notices](THIRD_PARTY.txt), [AutoEq terms](data/AutoEq-LICENSE.txt) and [demo credits](control/assets/README.md).
