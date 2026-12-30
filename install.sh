#!/usr/bin/env bash
# Per-user install. No audio session or login startup is switched on here.
set -euo pipefail
cd "$(dirname "$0")"
features=(--features neural)
control_only=false
prebuilt=false
panel=none
for opt in "$@"; do
  case "$opt" in
    --without-neural) features=() ;;
    --control-only) control_only=true ;;
    --prebuilt) prebuilt=true ;;
    --noctalia-files) panel=files ;;
    --noctalia) panel=enable ;;
    --bind-volume) panel=bind ;;
    *) echo "Usage: $0 [--control-only] [--without-neural | --prebuilt] [--noctalia-files | --noctalia | --bind-volume]" >&2; exit 2 ;;
  esac
done

dest="${DESTDIR:-}"
base="$dest$HOME/.local"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
units="$dest$config/systemd/user"
plugins="${NOCTALIA_DATA_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}}/noctalia/plugins"
binding="${NOCTALIA_CONFIG_HOME:-$config}/noctalia/hifi-curve.toml"
build="${CARGO_TARGET_DIR:-target}/release"

if $prebuilt; then
  if [ "${#features[@]}" -eq 0 ]; then
    echo "Use a source build for --without-neural." >&2
    exit 2
  fi
  build=bin
  if ! $control_only; then
    # The release DSP uses the glibc 2.43 version of log10f.
    libc=$(getconf GNU_LIBC_VERSION 2>/dev/null || true)
    if [[ "$(uname -m)" != x86_64 || "$libc" != "glibc "* ]] ||
       [[ "$(printf '%s\n' 2.43 "${libc#glibc }" | sort -V | head -1)" != 2.43 ]]; then
      echo "The binary bundle needs x86-64 and glibc 2.43+. Use the source installer instead." >&2
      exit 1
    fi
  fi
  "$build/hifi-control" --version
  if ! $control_only; then "$build/hifi-curve" --version; fi
elif $control_only; then
  cargo build --release --locked -p hifi-control
else
  cargo build --release --locked --workspace --lib --bins "${features[@]}"
fi

if ! $control_only; then
  install -Dm755 "$build/libhifi_curve.so" "$base/lib/hifi-curve/libhifi_curve.so"
  install -Dm755 "$build/hifi-curve" "$base/bin/hifi-curve"
  install -Dm644 hifi-curve.service "$units/hifi-curve.service"
  if [[ -z "$dest" ]] && systemctl --user is-active default.target >/dev/null 2>&1; then
    systemctl --user daemon-reload
  fi
fi
install -Dm755 "$build/hifi-control" "$base/bin/hifi-control"
echo "Run ~/.local/bin/hifi-control web to open the dashboard."
if [[ "$panel" == none ]]; then exit 0; fi

if [[ -e "$dest$plugins/hifi-curve" ]] &&
   ! grep -qx 'id = "rexllz/hifi-curve"' "$dest$plugins/hifi-curve/plugin.toml"; then
  echo "Existing plugin directory belongs to another plugin. Leaving it alone." >&2
  exit 1
fi
for file in plugin.toml panel.luau translations/en.json; do
  install -Dm644 "noctalia/hifi-curve/$file" "$dest$plugins/hifi-curve/$file"
done
if [[ "$panel" == files || -n "$dest" ]]; then exit 0; fi

noctalia plugins lint "$plugins/hifi-curve"
noctalia msg config-reload
noctalia msg plugins enable rexllz/hifi-curve
echo "Open the panel with noctalia msg panel-toggle rexllz/hifi-curve:panel"
if [[ "$panel" != bind ]]; then exit 0; fi

# Preserve explicit middle-click actions and never replace an existing file.
middle_action() {
  noctalia config export merged --credentials omit | awk '
    /^\[/ { volume = ($0 == "[widget.volume.actions]") }
    volume && /^middle = / {print}
  '
}
current=$(middle_action)
wanted='middle = "panel-toggle rexllz/hifi-curve:panel"'
if [[ "$current" == "$wanted" ]]; then exit 0; fi
if [[ -n "$current" || -e "$binding" || -L "$binding" ]]; then
  echo "Existing volume binding or file preserved. See docs/controls.md for manual setup." >&2
  exit 1
fi
mkdir -p "$(dirname "$binding")"
(set -C; cat noctalia/volume.toml > "$binding")
if ! noctalia config validate || [[ "$(middle_action)" != "$wanted" ]]; then
  if cmp -s noctalia/volume.toml "$binding"; then rm -- "$binding"; fi
  echo "Could not activate the binding. See docs/controls.md for manual setup." >&2
  exit 1
fi
noctalia msg config-reload
echo "Middle-click the volume icon to open Hi-Fi Curve."
