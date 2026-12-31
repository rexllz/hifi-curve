# Contributing

This project focuses on low-latency local stereo playback. Keep the audio callback allocation-free and avoid network access, personal identifiers and application-specific routing rules. Separate small, reviewable changes from experimental model updates.

## Before sending a change

Read the [routing and DSP design](docs/design.md) and [Air 2 validation](docs/adaptive.md) plus the [integration commands](docs/integration.md). Include a short description of the problem, how to reproduce it and checks you ran. Use a synthetic signal or material cleared for redistribution. For UI changes include a screenshot with public example content. Keep raw graph dumps, home paths, hardware identifiers, recording metadata and private audio out of reports.

```sh
cargo fmt --all --check
rustfmt --check --edition 2024 tests/windows/xaudio.rs tests/linux/alsa32.rs
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --all-features
cargo test --locked --all-features --example predictors
cargo build --release --locked --features neural --workspace --lib --bins --example session --example bench
bash -n install.sh
noctalia plugins lint noctalia
cargo run --release --locked --features neural --example session -- --browser --matrix
target/release/examples/session --adaptive --browser --matrix
target/release/examples/session --adaptive --controls
target/release/examples/session --film --retune
target/release/examples/session --adaptive --retune --high-rate
target/release/examples/session --adaptive --policy-restart
target/release/examples/session --adaptive --media
target/release/examples/session --adaptive --demo
target/release/examples/session --adaptive --live-soak 12 --high-rate
```

Run the integration test as a regular user with the dependencies in the report. It creates a private sound server, session bus and optional browser profile. The desktop filter can remain off. For compatibility changes, also run the relevant ALSA or Wine probe. For a model change, freeze a fresh holdout set and describe the data rights, separation, runtime, clean-signal effects, failures and listening protocol. Do not select parameters on published test results.

For changes to Adaptive Air, also follow the CPU and optional Vulkan checks in the [training guide](training/README.md). Never replace a checkpoint based on the published test panel.

## AutoEq data

See [rebuilding and verifying the index](data/README.md#updates). The submodule is a dependency pin only. A normal build works without fetching the upstream tree.

## Release checks

- Review changes to the locked dependency tree. Run `cargo audit` with a current RustSec database. Regenerate the notices using `cargo about generate --workspace --all-features --frozen docs/licenses.hbs -o THIRD_PARTY.txt`, normalize line endings to LF and trim trailing whitespace and empty lines. Review the licenses as well as the generated report.
- Build the [offline listening room](docs/browser.md) and verify a local clip, playback switching, loudness matching, ABX reset and the route diagram in a current browser. Test a narrow window. Build and check the [standalone product guide](site/README.md) in both languages.
- Test the packaged sources from an empty directory using the locked build. The staged install must copy the library, both binaries and unit without enabling the service. Keep local recordings, profiles, executable test clients and caches out of the archive.
- Include a checksum and preserve the version, MIT license, model card and dependency notices. Review the [reporting guidance](SECURITY.md) before making a public tracker available.

### Check the binary bundle

Rust can embed absolute paths from the Cargo cache in stripped binaries. Build in a clean directory, remap local paths and scan the staged files, including hidden directories. For example, run the following from the project root.

```sh
stage=$(mktemp -d) &&
RUSTFLAGS="--remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source" \
  DESTDIR="$stage" ./install.sh --noctalia-files &&
printf 'Staged in %s\n' "$stage" &&
grep -arFl -e "$HOME" -e "$PWD" "$stage"
```

Expect no matches (grep exit code 1). Check any separate Cargo, toolchain or build directories too. Unpack the finished archive into a new directory, install it with `DESTDIR="$(mktemp -d)" ./install.sh --prebuilt --noctalia-files` and compare its installed files with the originals.
