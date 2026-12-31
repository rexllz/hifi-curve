# Train and evaluate Adaptive Air

This separate Rust workspace is for offline experiments. Playback embeds the selected weights at build time and needs no training tools or GPU. See the [model card](../model/adaptive/README.md) and [held-out results](../docs/adaptive.md#held-out-recordings).

The [longer context study](studies/README.md), [two-stage experiment](studies/calibration.md) and [centered context experiment](studies/context.md) have reproducible patches, candidate weights and different evaluation panels. Keep their workspaces separate. To retrain Film, apply the two centered study patches in order on the pinned commit. To evaluate the shipping stream use the regular checkout and pass `film` as the model to `evaluate`. See the [comparison with the frozen experiment](studies/context.md).

The [detailed spectrum study](studies/detailed.md) tested 24 further fits of the second model. Better development control scores failed to transfer consistently to other panels, so these weights are for research only.

The [five-fold experiment](studies/crossfit.md) tested new first-stage corrections and low-pass training inputs. It reduced errors in the low-pass stress test but changed an original too much. [Stronger penalties on unwanted edits](studies/protected.md) also missed that control. The [two-prediction study](studies/blend.md) helped on six artificial filters but regressed on ordinary treble-rich clips. Use `summarize MANIFEST audit --paired-cuts OLD.csv NEW.csv` for these extended reports. The standard command rejects extra or missing conditions.

A [check with twelve more fits](studies/reduce.md#outcome) tested whether a network that only reduces a proposed edit could help on all three panels. It missed the broader-band requirement. A [12-fit study of player-declared PCM](studies/pcm.md#outcome) improved some of the quietest inputs but failed the maximum loss check. The 14 sets of epoch logs in [the results directory](../docs/results/adaptive) record 273 fits and 4,368 epochs, including retries of an earlier configuration and intermediate fits for cross-validation. Only two of these fitted models are in the Air 2 and Film playback paths.

The [continuous movie check](studies/soundtracks.md) evaluates two short films and a trailer with both fixed renderers. It does not train on them.

The [ODAQ study](studies/odaq.md) asks how well the frequency metrics follow existing listening scores on other audio. The desktop outputs have no human ratings. Recompute the statistics from the [paired table](../docs/results/adaptive/odaq.csv) without downloading any recordings.

The [full-band experiment](studies/fullband.md) tests a different task on audio that still has treble after compression. The [projection comparison](studies/distribution.md), [transient study](studies/transient.md), [independent detector](studies/detector.md) and [36 smaller models](studies/compact.md) test refinements. The offline checkpoints are separate from the three desktop choices.

## Inspect the results without downloading audio

Start at the root of a current checkout. This requires the [Linux build prerequisites](../README.md#build-and-try) and a current stable Rust toolchain. Reference runs used Rust 1.101.0 on Linux x86-64.

```sh
cd training
manifest=../model/adaptive/sources.txt
scores=../docs/results/adaptive
cargo run --locked --release --bin summarize -- "$manifest" test \
    "$scores/adaptive.csv" "$scores/linear.csv" "$scores/classic.csv"
cargo run --locked --release --bin summarize -- "$manifest" reserve \
    "$scores/original-reserve.csv" "$scores/revised-reserve.csv"
cargo run --locked --release --bin summarize -- ../model/adaptive/supplementary.txt audit \
    "$scores/current-supplementary.csv" "$scores/candidate-supplementary.csv"
cargo run --locked --release --bin summarize -- ../model/adaptive/independent.txt audit \
    "$scores/revised-independent.csv" "$scores/original-independent.csv" "$scores/classic-independent.csv"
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

The selected checkpoint from the original GPU run came from epoch 4. The GPU-enabled automatic replay reproduced the same SHA-256 on the reference host. The [CPU log](../model/adaptive/drop-cpu-fit.csv) and [automatic log](../model/adaptive/drop-auto-fit.csv) include elapsed seconds from shuffling through validation in each epoch. They exclude downloads, data preparation, feature loading, backend calibration and writing the epoch checkpoint.

## Compare more training audio and a longer prediction window

The [run table](../docs/results/adaptive/trials.csv) records all 29 additional GPU fits and the [per-epoch metrics](../docs/results/adaptive/epochs.csv) include every epoch. For a row, choose the 60 s training limit with `--extended` and 22 conditions with `--varied`. Use the `wide` fitter feature at 669,208 coefficients. Prefix each space-separated modifier with `--` for `fit --auto`. An empty field uses the plain model. Apply `--ahead` consistently to extraction and evaluation when listed. All render columns use the same [revised renderer](https://github.com/rexllz/hifi-curve/tree/881aced) and the dev set. A positive gain means lower magnitude error. The elapsed sum excludes backend selection, evaluation renders and setup. Each row trained for 16 epochs and used the lowest development score. The table includes hashes for the selected epoch of each run. The [separate window study](studies/README.md) adds 55 runs and one explicitly experimental checkpoint outside the installer.

The following switches are offline experiments. The ordinary live path stays causal. Start with a fresh work directory for each preparation recipe. The largest recipe needs about 100 GiB on disk and 10 GiB of free RAM. The extra files are training data only.

```sh
"$bin/prepare" "$manifest" "$work" --download --extended --varied
"$bin/extract" "$manifest" "$work" --ahead
"$bin/fit" "$manifest" "$work" "$work/ahead" --ahead --auto --dropout --balanced
"$bin/evaluate" "$manifest" "$work" dev "$work/ahead/best.f32le" --ahead > "$work/dev-ahead.csv"
"$bin/summarize" "$manifest" dev "$work/dev-ahead.csv"
```

- `--extended` permits up to 60 seconds from each training recording. All other partitions still use the first 20 seconds. FFmpeg can report an incomplete final stereo frame on training file 121768 in the extended run. Only complete frames enter processing.
- `--varied` adds MP3 and AAC at 80 kb/s, Opus at 32 kb/s, two resampling cutoffs spread across recordings using their checksums, and an AAC pass on the higher cutoff. Evaluation always uses the same 16 conditions.
- `--balanced` caps each training recording at eight batches of evenly spaced examples. `--guarded` softens the deficit label for target bands between −64 and −46 dB relative to the clean frame. Both leave validation examples untouched.
- `--ahead` uses eight future hops (20 ms) when estimating the band envelope. Use this flag consistently for extraction, fitting and evaluation. The shared context keeps the same feature width, blending 25% trailing and 75% upcoming log power in the second set of spectral bins. The two checkpoint layouts have the same number of coefficients but different feature semantics. The evaluator compensates for the extra delay and flushes the tail before scoring.
- `--weighted` multiplies the envelope loss by `1 + 0.75 × deficit × clamp((clean_dB + 42) / 24, −1, 1)`. This gives more weight to louder missing bands. The probability loss and checkpoint scoring stay unchanged. Both CPU and Vulkan implement the same multiplier.

### Test a wider network

The optional training feature `wide` changes the fitter's hidden width from 320 to 512. It does not select a different model for desktop playback. Both widths accept the same input rows. Use a separate run directory for each configuration. The evaluator recognizes the wider checkpoint by size. It still needs `--ahead` for a model trained with future context.

```sh
cargo run --locked --release --features gpu,wide --bin fit -- \
    "$manifest" "$work" "$work/wider" --auto --dropout --weighted --ahead
"$bin/evaluate" "$manifest" "$work" dev "$work/wider/best.f32le" --ahead > "$work/wider.csv"
"$bin/summarize" "$manifest" dev "$work/wider.csv"
```

An improved fitting loss alone does not qualify a model for playback. Compare the complete development renders, edits to clean inputs and weak-treble material, large regressions and processing time before freezing a candidate.

## Replay the frozen test

The test and reserve have both been scored. Future tuning needs new independent material. For historical results use checkout `db4d2d0` for the original test and original reserve renders, or `881aced` for the revised reserve. The commands below use the renderer from the current checkout. They leave the weights untouched.

```sh
"$bin/evaluate" "$manifest" "$work" test bundled > "$work/adaptive.csv"
"$bin/evaluate" "$manifest" "$work" reserve bundled > "$work/reserve.csv"
"$bin/evaluate" "$manifest" "$work" test classic > "$work/classic.csv"
"$bin/evaluate" "$manifest" "$work" test ../model/adaptive/linear.f32le --linear > "$work/linear.csv"
"$bin/summarize" "$manifest" test "$work/adaptive.csv" "$work/linear.csv" "$work/classic.csv"
sha256sum "$work/selected/best.f32le" ../model/adaptive/large.f32le
```

Each output includes alignment diagnostics, median estimated edge, fraction of all active synthesis hops, relative RMS edit, peak edit, newly overflowing samples and low- and upper-band comparisons. An absent Classic activity value means no meter. The raw error values can exceed 100%. A single recording yields many correlated observations. Report negative controls and regressions even when the average improves.

## Repeat the window study panels

These recordings have already been evaluated. Use a normal unpatched build in `training` for the 5 ms model and Classic. Read [source and license information](../model/adaptive/README.md#additional-recordings-for-the-window-study) first. The files below have different names but the same split label. All parameters are fixed in the checkout.

```sh
cargo build --release --locked --bins
bin=target/release
work=$(mktemp -d /var/tmp/air-check.XXXXXXXX)
for set in supplementary independent
do
    panel="../model/adaptive/$set.txt"
    "$bin/prepare" "$panel" "$work" --download
    "$bin/evaluate" "$panel" "$work" audit bundled > "$work/$set.csv"
    "$bin/summarize" "$panel" audit "$work/$set.csv"
done
"$bin/evaluate" "$panel" "$work" audit classic > "$work/classic.csv"
```

Use [the study build](studies/README.md#reproduce-the-65-ms-candidate) for the 65 ms supplementary run. The original adaptive renderer used the evaluator at `db4d2d0` with the current independent manifest. The [new report](../docs/adaptive.md#final-87-recording-check) includes both unsuccessful and successful trials.

## Isolated instruments

The [instrument panel](../model/adaptive/README.md#separate-instrument-check) stresses clean tones and transients. Use the ordinary preparation and evaluation commands with `../model/adaptive/instruments.txt` and the `audit` split. These files come from the pinned university sample paths. The fitter only loads train and development rows. Each instrument is evaluated in the same 16 conditions as a song.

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

The final command needs a hardware Vulkan adapter. It compares optimizer state on full batches and tails of 403 and 1 examples, including dropout and augmentation. The separate inference test submits one live-sized feature vector at a time and waits for all 24 predictions. Run it on an idle machine with `cargo test --release --locked --features gpu --bin fit single_hop_latency -- --ignored --nocapture`. The [timing comparison](../docs/adaptive.md#training-throughput-and-playback-latency) explains why the playback callback remains CPU-only.

The training workspace has a separate lockfile. Its offline tools and GPU shaders are unnecessary for the normal user installation. Once results are saved, the private work directory can be removed.
