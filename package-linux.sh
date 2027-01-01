#!/bin/sh
# Build the Linux bundle: dist/hifi-curve-VERSION-linux-x86_64.tar.gz and its checksum.
# The result runs on the builder's glibc and newer, so build on an old distribution.
set -eu
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
name="hifi-curve-$version-linux-$(uname -m)"
target=${CARGO_TARGET_DIR:-target}
# Keep the builder's own directories out of the programs.
RUSTFLAGS="--remap-path-prefix=$PWD=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
    cargo build --release --locked --workspace --lib --bins --features neural
out="dist/$name"
rm -rf "$out"
mkdir -p "$out/bin"
install -m755 "$target/release/hifi-curve" "$target/release/hifi-control" "$target/release/libhifi_curve.so" "$out/bin/"
install -m755 install.sh "$out/"
install -m644 LICENSE THIRD_PARTY.txt hifi-curve.service "$out/"
install -Dm644 data/AutoEq-LICENSE.txt "$out/data/AutoEq-LICENSE.txt"
install -Dm644 control/assets/README.md "$out/control/assets/README.md"
install -Dm644 noctalia/volume.toml "$out/noctalia/volume.toml"
for file in plugin.toml panel.luau translations/en.json; do
    install -Dm644 "noctalia/hifi-curve/$file" "$out/noctalia/hifi-curve/$file"
done
sed "s/@VERSION@/$version/g" docs/bundle.md > "$out/README.md"
"$out/bin/hifi-curve" --version
"$out/bin/hifi-control" --version
tar -C dist --sort=name --mtime="@$(git log -1 --format=%ct 2>/dev/null || date +%s)" \
    --owner=0 --group=0 --numeric-owner -cf - "$name" | gzip -9n > "dist/$name.tar.gz"
rm -rf "$out"
(cd dist && sha256sum "$name.tar.gz" | tee SHA256SUMS)
