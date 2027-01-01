# Air 2 training and evaluation

Playback embeds the [released weights](../model/adaptive/README.md). This separate Rust workspace provides the CPU and optional Vulkan trainer, data preparation and measurement tools. Installing the [Linux player](../README.md) skips this workspace.

## Inspect the results without downloading audio

Start at the root of a current checkout. This requires the [Linux build prerequisites](../README.md#build-and-try) and a current stable Rust toolchain. Reference runs used Rust 1.101.0 on Linux x86-64.

```sh
cd training
manifest=../model/adaptive/sources.txt
scores=../docs/results/adaptive
cargo run --locked --release --bin summarize -- "$manifest" test \
    "$scores/adaptive.csv" "$scores/linear.csv" "$scores/classic.csv"
cargo run --locked --release --bin summarize -- ../model/adaptive/independent.txt audit \
    "$scores/classic-independent.csv" "$scores/revised-independent.csv"
cargo run --locked --release --bin summarize -- ../model/adaptive/context.txt audit \
    "$scores/live-context.csv" "$scores/centered-context.csv"
cargo test --release --locked --bin summarize declared_rate_audit -- --nocapture
```

The summary checks complete recording/condition keys and compares identical dry data. When comparing files, the first is the baseline. Positive paired differences indicate lower error in the later file. For a sensitivity check, the tool samples whole recordings with replacement 10,000 times using a fixed seed and reports the 2.5th and 97.5th percentiles of recording means. Conditions within a recording stay together. It reports median dry and processed error, median and mean paired reductions, worst individual change, and counts at a 1 percentage point threshold. The two band summaries use the same reference screen. The clean controls and variants of weak-treble references are retained. `encoded` includes the twelve codec and transcode conditions. `all` also includes the three simulated low-pass filters. The summary prints any questionable time origins without deleting the rows.

## Prepare a private work directory

Continue in `training/`. Allow about 45 GiB of local storage and at least 4 GiB of free RAM for the fitter. Prefer a local disk over a memory-backed temporary filesystem. The source manifest is fixed. Review [recording provenance](../model/adaptive/README.md#recording-provenance) before downloading. The download step uses curl over HTTPS with a size bound and SHA-256 checks. Install `ffprobe` alongside FFmpeg. FFmpeg needs AAC, libmp3lame, libopus and libvorbis. The reference build used FFmpeg n9.1.

```sh
cargo build --release --locked --bins --features gpu
bin=target/release
work=$(mktemp -d "$PWD/target/air.XXXXXXXX")
"$bin/prepare" "$manifest" "$work" --download
"$bin/extract" "$manifest" "$work"
```

If you override `CARGO_TARGET_DIR`, adjust the two paths under `target` accordingly. Omit `--features gpu` for a CPU-only build. A GPU-enabled build supports both paths. The optional compute backend uses wgpu, WGSL and Vulkan. No specific GPU vendor or CUDA toolkit is required.

Only `prepare --download` fetches recordings. An existing `$work/raw/ID` is always checked before use. To reuse checked recordings, rerun `prepare` without the download flag. It caches decoded pairs under `pairs/` and marks them complete only after all variants have been generated. The cache key includes the source, encoder build and preparation recipe. The feature cache also distinguishes the split and extractor. Use a new work directory for a changed signal pipeline or an independent reproduction. Keep raw files, features and transient optimizer state out of version control.

Every condition is decoded to the same two-channel 48 kHz float format before analysis. The preparation tool probes the first audio stream even on a cache hit. Accepted sources are mono or stereo linear PCM (16–64 bit signed integer or 32/64 bit float) or FLAC, at 44.1 kHz or above. A lossless container can hold previously compressed content. File and codec checks only verify the current representation. Training and model selection need four seconds. The external `audit` partition permits two seconds for short effects. A truncated variant outside the final packet tolerance of 4,096 frames invalidates its recording's cached set. The updated recipe rebuilds previous caches once.

For a confidence interval and both frequency bands on each individual condition, use `summarize MANIFEST SPLIT --cases SCORES.csv`. The standard summary shows the aggregate intervals.

| Condition | Preparation |
| --- | --- |
| `clean` | Reference excerpt up to 20 seconds |
| `mp348`, `mp364`, `mp396`, `mp3128` | MP3 at 48, 64, 96 and 128 kb/s |
| `aac64`, `aac96`, `aac160` | AAC at 64, 96 and 160 kb/s |
| `opus48`, `opus96`, `vorbis` | Opus at 48 and 96 kb/s and Vorbis at 80 kb/s |
| `aac96opus64`, `mp364aac128` | AAC 96 → Opus 64 and MP3 64 → AAC 128 kb/s |
| `lp8`, `lp11`, `lp16` | Convert to 16, 22.05 or 32 kHz float PCM and back |

Only train and dev produce feature caches. A row holds 256 features and 24 targets as little-endian floats. The extractor checks the time origin, reports excluded pairs on stderr and skips silent windows. Keep these logs for comparison.

## Choose a backend and fit

```sh
"$bin/fit" "$manifest" "$work" "$work/selected" --auto --dropout
"$bin/fit" "$manifest" "$work" "$work/linear" --cpu --linear
"$bin/evaluate" "$manifest" "$work" dev "$work/selected/best.f32le" > "$work/dev.csv"
"$bin/summarize" "$manifest" dev "$work/dev.csv"
```

- `--auto` is the default. A Vulkan build tries a high-performance hardware adapter. It times identical temporary models on CPU and GPU, including batch transfer and queue completion. Each backend gets 32 warmup steps and three windows of 32 steps. The lower median time wins. The probe uses training rows only and discards its model. No usable Vulkan adapter means CPU training. A CPU-only build skips the probe.
- `--cpu` and `--gpu` skip the comparison. Forcing GPU requires a GPU build and a working Vulkan driver. All configurations allow CPU-based validation. The trainer stages one batch at a time with bounded queued submissions. Audio decoding and feature extraction use the CPU.
- `--dropout` selects 20% inverted dropout on hidden activations. `--augment` adds spectral tilt and jitter during training. `--linear` selects the linear control and excludes dropout. `--pilot` runs one epoch over the first twelve manifest entries, using only the train and dev partitions.
- `--resume` continues from the latest completed epoch. Supply the same model, split and regularization options. It verifies a fingerprint of the manifest, settings and feature data. It restores weights, both Adam moments, the saved best predictor and the metrics log. A backend change is allowed and can affect rounding. A run-directory lock prevents concurrent writers. Use distinct directories for comparisons.
- The reference comparison set `RAYON_NUM_THREADS=9` for both large-network fits and 3 for the CPU linear baseline. Leaving it unset uses the local Rayon default. Use the same thread count and system load for a fair comparison. No universal worker count is assumed.

The released checkpoint comes from epoch 4. GPU and CPU training can diverge slightly across devices. Use the SHA-256 in the [model card](../model/adaptive/README.md#released-weights) to identify the exact release file.


## Evaluate a checkpoint

Use the development split to compare changes. The published test, reserve and audit panels have already been scored. Use a fresh set for independent confirmation of a new model. These commands use the current renderer.

```sh
"$bin/evaluate" "$manifest" "$work" test bundled > "$work/adaptive.csv"
"$bin/evaluate" "$manifest" "$work" reserve bundled > "$work/reserve.csv"
"$bin/evaluate" "$manifest" "$work" test classic > "$work/classic.csv"
"$bin/evaluate" "$manifest" "$work" test ../model/adaptive/linear.f32le --linear > "$work/linear.csv"
"$bin/summarize" "$manifest" test "$work/adaptive.csv" "$work/linear.csv" "$work/classic.csv"
sha256sum "$work/selected/best.f32le" ../model/adaptive/large.f32le
```


The second stage has a different training objective. The [pinned Film recipe](https://github.com/rexllz/otofex/blob/eed32ed980323ab56aed894437c82f6dcaaa30ea/training/studies/context.md#reproduce) uses the same recording partitions and a frozen first stage. That page names two commits by earlier IDs: use `013d1d0` for `4818346` and `ea596b2` for `04d147d`. The runtime loads its weights from [film.f32le](../model/adaptive/film.f32le). Compare both stages using the [playback probes](../docs/integration.md) and [paired measurements](../docs/adaptive.md).

For external audio, credits and reproduction details see [evaluation references](references.md). Only original weights, manifests and numerical results are included here.

## Engineering checks

```sh
cargo fmt --all --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo clippy --release --locked --all-targets --features gpu -- -D warnings
cargo clippy --release --locked --all-targets --all-features -- -D warnings
cargo test --release --locked --all-targets --features gpu
cargo test --release --locked --all-targets --all-features
cargo test --release --locked --features gpu --bin fit -- --ignored --test-threads=1 --nocapture
cargo test --release --locked --features gpu,wide --bin fit -- --ignored --test-threads=1 --nocapture
```

The final command needs a hardware Vulkan adapter. It compares optimizer state on full batches and tails of 403 and 1 examples, including dropout and augmentation. The separate inference test submits one live-sized feature vector at a time and waits for all 24 predictions. Run it on an idle machine with `cargo test --release --locked --features gpu --bin fit single_hop_latency -- --ignored --nocapture`. The playback callback runs on the CPU.

The training workspace has a separate lockfile. Its offline tools and GPU shaders are unnecessary for the normal user installation. Once results are saved, the private work directory can be removed.
