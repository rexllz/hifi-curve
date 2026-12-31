# Does looking ahead help music playback?

A movie can tolerate more buffering than a game. We tested whether the additional audio improves the estimated treble envelope. The 65 ms system described here is an offline experiment. The Linux installer uses the [causal model](../../model/adaptive/README.md), which runs on the CPU with a 5 ms DSP delay at 48 kHz. The installer omits the 65 ms candidate. It includes the [later Film checkpoint](context.md) for a separate optional listening trial.

For a separate experiment that learns how much of the correction to keep, see [Gain calibration](calibration.md). It adds four fits to the 84 described here.

For the next eight fits see [Film](context.md). An independent set of [sixteen more runs](fullband.md) looks at compressed inputs with high frequencies still present.

## What we compared

The first [29 fits](../../docs/results/adaptive/trials.csv) used the normal features. The next [55 fits](../../docs/results/adaptive/window-trials.csv) tested combinations of analysis length, context, labels and model width. See the [per-epoch logs](../../docs/results/adaptive/window-epochs.csv). Each run completed 16 epochs. These are closely related fits on the same source pool, including one deliberate repeat. There are 83 distinct checkpoint hashes. All 84 runs selected Vulkan after measuring batch time on both backends. Each exported checkpoint was also recreated from saved optimizer state and compared byte for byte.

The study patch applies only to a separate checkout. It keeps 256 input values, using 110 current spectral bins, 22 bands each of trailing power at 60, 320 and 12 ms, peak concentration, level change and stereo contrast, 12 trailing peak measures and two global cues. A future window replaces some trailing features. Read [temporal.patch](temporal.patch) for the exact analysis, target and synthesis changes. The study's feature layout is incompatible with the desktop model even when the file sizes match.

| Run prefix | Build variable `AIR_STUDY` | Analysis and labels |
| --- | --- | --- |
| `multiscale`, `multilong` | `multiscale` | 5 ms analysis. Optional 20 ms of future power replaces the fast estimate. |
| `envelope` | `envelope` | Triangular smoothing over ±10 ms of reference energy for training targets only |
| `window2`, `window4`, `window8` | Same as prefix | 10, 20 or 40 ms FFT windows. Match smoothing times and aggregate back to 200 Hz bins. |
| `horizon`, `confirmation` | `horizon` | 5 ms analysis. With `--ahead`, use upcoming power over both 10 and 60 ms instead of fast history and per-band stereo contrast. |
| `anchor` | `anchor` | Train relative to the 4–7 kHz region. Add the bounded offset back in the renderer. |
| `signal`, `salient` | Same as prefix | Reduce training confidence for faint missing bands. Only `signal` also uses the relative target. |
| `horizon2`, `anchor2` | Same as prefix | Corresponding feature sets with 10 ms analysis |

Use the table's `modifiers` field as space-separated `fit` flags, adding `--` to each. Pass `--ahead` to extract and evaluate as well when present. For `horizon` and the rows below it in this table, that flag adds 60 ms. The other study families add 20 ms. Without it the analysis window alone determines the delay. Choose the `wide` training feature at 669,208 coefficients. For 60 s and 22 conditions, prepare a separate cache with `--extended --varied`. The [training guide](../README.md) explains the two data recipes. Longer FFT windows use a coarser training stride. The dev panel has the same clips and conditions for every candidate.

## Frozen comparison

On the [development panel](../../docs/results/adaptive/horizon-dev.csv), `horizon/wide` had the largest average 12–20 kHz gain, improved the 8–20 kHz mean and had no losses of 1 percentage point or more in either band. It improved the 12–20 kHz average from 4.426 to 4.541 percentage points and the 8–20 kHz average from 2.271 to 2.312. This small gain was selected from many trials. It may disappear on new audio. The clean and weak-treble maximum edits were −43.59 and −38.29 dB relative to input. `confirmation/repeatwide` reproduced the weights and all development scores from a fresh build.

- **Live baseline** uses the renderer at [881aced](https://github.com/rexllz/hifi-curve/tree/881aced) and the original 295,384-coefficient `large.f32le`.
- **Single candidate** uses [horizon.f32le](horizon.f32le), the original MIT-licensed experimental weights. A 256 → 512 → 512 → 512 → 24 network reads 60 ms ahead. The 5 ms analysis plus that context gives 3,120 frames at 48 kHz. Weights are 2,676,832 bytes of little-endian FP32 with the same layer order as the [runtime network](../../model/adaptive/README.md).
- **Decision rule** compares this pair on 44 new recordings. Require a positive paired gain in both bands with both lower recording-bootstrap bounds above zero. Also require no increase in sample overs, losses of at least 1 pp, or clean edits above −60 dB. Reject a worsening of more than 1 pp in either worst loss or more than 1 dB in the largest clean edit. This is a conservative engineering screen. Listening is still needed even if all checks pass.
- **Final check** uses another 87 recordings after deciding which renderer to keep. Neither panel is used to optimize the model or search for a replacement. Both use the reference threshold and paired definitions in [Adaptive Air](../../docs/adaptive.md).

| Frozen input | SHA-256 |
| --- | --- |
| `horizon.f32le` | `fc0ec651c85c87073b1fe37bd0824fc8feb28474147cf84e0c9f5fe3937a667b` |
| [supplementary.txt](../../model/adaptive/supplementary.txt) | `aa0a957dc4f48e26401158f426adb32bf87c16c613d1370d8edc4e056992741c` |
| [independent.txt](../../model/adaptive/independent.txt) | `d3537c76cff1e7f309c71ff7023ed25471b2e3fe05f85928b5c751498f7fcb5f` |

## Reproduce the 65 ms candidate

Use a full checkout that includes `cdec1e5`, a large local scratch disk, and the [training prerequisites](../README.md#prepare-a-private-work-directory). The patch isolates the experimental analysis and evaluator from production. Use a separate target directory to avoid overwriting any installed or development binaries. Start in the main checkout.

```sh
root=$PWD
study="$root/training/studies"
work=$(mktemp -d /var/tmp/air-study.XXXXXXXX)
mkdir "$work/tree"
git archive cdec1e5 | tar -xf - -C "$work/tree"
cd "$work/tree"
git apply "$study/temporal.patch"
export AIR_STUDY=horizon
export CARGO_TARGET_DIR="$work/build"
cd training
cargo build --locked --release --features gpu,wide --bins
bin="$CARGO_TARGET_DIR/release"
manifest="$root/model/adaptive/sources.txt"
"$bin/prepare" "$manifest" "$work/data" --download
"$bin/extract" "$manifest" "$work/data" --ahead
"$bin/fit" "$manifest" "$work/data" "$work/candidate" --auto --dropout --ahead
"$bin/evaluate" "$manifest" "$work/data" dev "$work/candidate/best.f32le" --ahead > "$work/dev.csv"
"$bin/summarize" "$manifest" dev "$root/docs/results/adaptive/revised-dev.csv" "$work/dev.csv"
sha256sum "$work/candidate/best.f32le" "$study/horizon.f32le"
```

A different GPU, backend, compiler or encoder can change the exact bytes. The reference run used nine CPU workers during the speed probe. The model path can point to the published checkpoint to skip extraction and fitting. To render the decision panel, keep the patched evaluator from above.

```sh
panel="$root/model/adaptive/supplementary.txt"
"$bin/prepare" "$panel" "$work/extra" --download
"$bin/evaluate" "$panel" "$work/extra" audit "$study/horizon.f32le" --ahead > "$work/candidate.csv"
```

Use the **unmodified** training build for all desktop checkpoints. The study code changes the meaning of the inputs, and applies only to offline measurements and the separate listening lab.
