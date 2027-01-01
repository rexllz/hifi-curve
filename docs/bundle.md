# Otofex @VERSION@ for Linux

A system-wide equalizer for Linux. EQ, treble repair and up to 192 kHz output, for every app. The treble repair is optional and made for low-bitrate audio. Everything runs on your computer.

You need x86-64, glibc 2.39 or newer, PipeWire, WirePlumber 0.5 or newer, systemd user services, `wpctl`, `xdg-open` and a browser. The installer checks the first three.

Air and Air+ work the same on every supported system. Film adds about 90 ms of delay. PipeWire 1.6 tells video players about it, so picture and sound stay together. Older versions, such as 1.4 in Debian 13 and Fedora 43, do not, so sound can lag behind video while Film is on. Use Air or Air+ there.

## Install

Run this from this folder as your normal user. It writes only to your user folders. Effects and login startup stay off.

```sh
./install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

Add `--noctalia` to install or update the optional Noctalia panel too. The commands keep the project's earlier name, Hi-Fi Curve, so older installations upgrade in place. When upgrading, close open dashboards first.

## Turn it off or remove it

```sh
~/.local/bin/hifi-control off
./install.sh --uninstall
```

The first command returns to direct playback. The second also removes the installed files and keeps your settings. Closing the browser tab alone leaves processing running.

[Controls](https://github.com/rexllz/otofex/blob/v@VERSION@/docs/controls.md) · [Security](https://github.com/rexllz/otofex/blob/v@VERSION@/SECURITY.md) · [Model card](https://github.com/rexllz/otofex/blob/v@VERSION@/model/README.md) · [Demo credits](control/assets/README.md) · [License](LICENSE) · [Third-party notices](THIRD_PARTY.txt)
