# Air models

The neural build offers two CPU renderers. [Adaptive Air](adaptive/README.md) uses 295,384 parameters, the live playback route and an 8–20 kHz target. Its [training workspace](../training/README.md) and [evaluation](../docs/adaptive.md) are separate from the older experiments below.

## Classic Air

Air is an optional stereo-linked high-band envelope estimator. The model and weights are original project work licensed under the root [MIT license](../LICENSE). No downloaded model is used.

CPU playback uses the same weights at every supported graph rate. The [multirate path](../docs/design.md#multirate-air) converts only the analysis copy and the predicted correction. A 192 kHz output still uses the 48 kHz model.

| Property | Value |
| --- | --- |
| Network | 46 features → 32 leaky-ReLU units → 8 predictions |
| Checkpoint | `fast.f32le`, 1,768 FP32 parameters, 7,072 bytes, row-major with bias last |
| SHA-256 | `f31373d1e976dcb35493859cf7dd066e5098d1e816830e68eb1bcb7f8d6083c0` |
| Signal | Stereo 48 kHz, 240-sample sine windows and 120-sample hops |
| Features | 22 relative band energies, 22 temporal differences, level and stereo difference |
| Objective | Robust error on the correction needed in eight 1 kHz bands from 12 to 20 kHz |
| Rendering | Donors from 6–12 kHz, common stereo gains, upper-band residual at up to 22% mix |
| Splits | 14 training files, 3 validation files and 8 original test files. Two additional 32-file evaluation panels. |

## Provenance and fitting

[Source manifest](sources.txt), [audit manifest](unseen.txt) and [0.2 holdout](holdout.txt) contain partitions, public recording IDs, SHA-256 values and paths in a [pinned music archive](https://github.com/SoundSafari/CC0-1.0-Music/tree/655388f987eacf6d08d73080fcc3e727f267bfde). See [source and license checks](PROVENANCE.md) for exceptions to the archive label. The only audio bundled with the controller is the [CC0 demo excerpt](../control/assets/README.md) from the training partition. Only recordings in the training partition are used for gradients. A different validation partition chooses the saved epoch. The fixed listening preference has a separate seven-clip origin documented in [preference.csv](preference.csv). The leading c in four IDs identifies excerpts from an earlier evaluation. It is separate from Air's network training.

The Rust trainer uses deterministic shuffling from seed 812314557, Adam updates, 128-frame batches and 20 epochs. Inputs are the first 25 seconds or less of each example, plus locally encoded AAC-LC at 64, 96 and 160 kb/s. The reference is the decoded source. The cited run used 521,014 training frames and 113,504 validation frames. Overlapping windows are correlated. The chosen epoch was 5. Validation target MAE was 3.291 dB versus 8.356 dB for a zero-correction predictor. This measures envelope prediction before rendering. It is insufficient to establish generalization or subjective quality.

## Reproduce locally

Run from the repository root in a working copy with at least 2 GB free. These examples need curl, sha256sum and FFmpeg with AAC, libmp3lame and libopus. Network access is confined to the explicit download step. A second run without `--download` uses the checked local files. Existing generated pairs may be overwritten.

```sh
cargo run --release --locked --example prepare -- --download
cargo run --release --locked --features neural --example train
sha256sum trained.f32le model/fast.f32le
cmp trained.f32le model/fast.f32le
cargo run --release --locked --example prepare -- --audit --download
cargo run --release --locked --features neural --example audit > my-audit.csv
```

The reproduced checkpoint matched byte-for-byte on the reference build. Toolchain, encoder and CPU floating-point differences may change the bytes on other machines. The training command writes a new file outside the model directory. The embedded model stays frozen until deliberately replaced and rebuilt.

## Linear control and additional codecs

After preparing both manifests, the extended comparison requires about 5 GB for audio and intermediate data. The linear control is fitted from the original training split on every run. The neural weights remain frozen. Both predictors use the same gate and rendering code.

```sh
cargo run --release --locked --example prepare -- --audit --extended
cargo run --release --locked --features neural --example predictors > my-predictors.csv
```

Allow about 8 GB in total to include the 0.2 panel. Keep the original training pairs for fitting the control.

```sh
cargo run --release --locked --example prepare -- --holdout --extended --download
cargo run --release --locked --features neural --example predictors -- --holdout > my-holdout.csv
```

See [the current comparisons](../docs/validation.md) and [protocol](../docs/method.md). Repeated encodes of the same recording are correlated. Additional conditions extend the analysis of the same material, without increasing the number of independent artists.

## Limitations

An upper-band envelope cannot identify the missing waveform or reconstruct a listener's acoustic transfer function. Generated partials can add false detail and change spatial cues. Even clean recordings can have intentional spectral gaps. The controller suppresses isolated tones and favors broad donors with a clear edge. The gate can still mistake intentional filtering for codec damage. See the [current results](../docs/validation.md) for regressions by condition. Use Balanced or Reference for material where this trade-off is inappropriate.
