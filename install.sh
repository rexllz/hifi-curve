#!/usr/bin/env bash
# Install the current checkout for this user. This never starts or enables a filter.
set -euo pipefail
cd "$(dirname "$0")"
features=(--features neural)
case "${1:-}" in
  "") ;;
  --without-neural) features=() ;;
  *) echo "Usage: $0 [--without-neural]" >&2; exit 2 ;;
esac
dest="${DESTDIR:-}"
base="$dest$HOME/.local"
units="$dest${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
cargo build --locked --release --lib --bins "${features[@]}"
build="${CARGO_TARGET_DIR:-target}/release"
install -Dm755 "$build/libhifi_curve.so" "$base/lib/hifi-curve/libhifi_curve.so"
install -Dm755 "$build/hifi-curve" "$base/bin/hifi-curve"
install -Dm644 hifi-curve.service "$units/hifi-curve.service"
if [[ -z "$dest" ]] && systemctl --user is-active default.target >/dev/null 2>&1; then
  systemctl --user daemon-reload
fi
echo "Hi-Fi Curve installed. No routing changes were made."
echo "Run ~/.local/bin/hifi-curve run to try it until Ctrl+C."
echo "Run ~/.local/bin/hifi-curve on to enable at login, or off to disable."
