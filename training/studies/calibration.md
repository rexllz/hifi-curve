# Can a second stage learn how much of Air 2 to keep?

This is an offline experiment. The desktop installer and listening room never load these weights. It tests a different use of extra delay from the [65 ms study](README.md). Every comparison below uses the same 5 ms renderer as its starting point.

## Method

1. Capture the stereo difference between the aligned 5 ms output and the input. Keep the original samples on a separate path.
2. Analyze the input and the difference in 2,048-sample Hann windows at 48 kHz, with a 512-sample hop. A live implementation buffering a full window would need about 42.67 ms in addition to the 5 ms first stage. This is an estimate. The study program processes files.
3. On train and dev only, a teacher tries gain factors from 0 through 2 in steps of 0.25 on the difference. For each 1 kHz band from 8 to 20 kHz it chooses the factor minimizing squared magnitude error against the clean reference across both channels. It also measures how useful the original edit was.
4. Fit a second 256 → 320 → 320 → 320 → 24 estimator to predict those factors and 12 confidence values. Features include spectrum, motion, stereo contrast, peak concentration, short and long history and the first stage's additions. The predictor has no clean input. It can learn from mistakes on the training recordings, which the first model also saw. Generalization has to be checked elsewhere.
5. Apply linked gains to the correction. With `--bounded`, allow boosts only with diffuse, changing donor bands and cap the window's 8–20 kHz correction power at 0.1% of the analyzed input power. Overlap-add the correction and limit only its contribution at samples with little headroom. This control never turns down the original.

The [study patch](calibration.patch) uses the standard 20 s recipe and 16 cases per track. There were 1,873,256 training and 258,058 development windows with enough generated energy for a label. Six training clips had no usable examples. End-to-end evaluation still includes inactive recordings. The metrics in the [four fit logs](../../docs/results/adaptive/calibration-epochs.csv) are in gain units. Selection score per epoch is 0.3 × absolute error + 0.7 × helpfulness-weighted absolute error + 0.5 × probability MSE. Vulkan won each CPU/GPU batch probe. All four runs completed 16 epochs.

## Development screen

Mean reduction in normalized spectral error relative to the damaged input, in percentage points. Higher is better. The same 20 of 29 development recordings pass the reference energy screen, with 15 degraded cases each. Loss counts use a 1 pp threshold. See the [metric definitions](../../docs/adaptive.md#held-out-recordings). No listening preference can be inferred.

| Method | 12–20 kHz | 8–20 kHz | Losses, 12–20 | Largest clean change, dB |
| --- | ---: | ---: | ---: | ---: |
| [5 ms baseline](../../docs/results/adaptive/revised-dev.csv) | 4.426 | 2.271 | 0 | −42.94 |
| Always multiply the edit by 1.5 | 4.38 | 2.64 | 9 | — |
| Teacher with access to the clean reference | 6.86 | 3.60 | 0 | — |
| Dropout, cap 2, guard 0, no bounds | 5.240 | 3.114 | 10 | −39.82 |
| [Regular](../../docs/results/adaptive/calibrated-dev.csv), bounded | 4.652 | 2.403 | 0 | −46.14 |
| Dropout, bounded | 4.673 | 2.407 | 0 | −43.08 |
| Dropout and balanced batches, bounded | 4.683 | 2.413 | 0 | −42.84 |
| Dropout and weighted loss, bounded | 4.625 | 2.401 | 0 | −42.08 |

The bounded rows use cap 2 and guard 1. Guard reduces the factor in proportion to estimated uncertainty. We explored caps, confidence penalties and energy limits on dev. The largest improvements with stronger edits came with more regressions. The regular fit at epoch 9 had the smallest peak clean change of the four bounded rows. Its worst 12–20 kHz loss was 0.58 pp. Its largest edit on weak-treble variants was −36.59 dB, up from −38.16 dB. The paired differences on dev were +0.226 and +0.132 pp. This is a selected result.

## Frozen test

Compare this one [calibration checkpoint](calibrated.f32le) against the 5 ms baseline on [38 separate recordings](../../model/adaptive/challenge.txt). Require both paired recording-bootstrap lower bounds to be positive, no extra losses of 1 pp or more, no extra sample overs or clean edits above −60 dB. Reject a worst loss more than 1 pp worse in either band, a largest clean edit over 1 dB worse or a largest weak-treble edit over 2 dB worse. Keep the earlier 44 and 87 recordings out of this comparison. Do not choose a replacement candidate on this panel.

| Artifact | SHA-256 |
| --- | --- |
| Manifest | `52527687600b1517255e038d15634bf9ac5fd6a4e0b318e45a1a4a823c536d4e` |
| Second stage, 1,181,536 bytes, MIT | `ac7e318bd34d05fae38f5516ed86d7905c98f3515e1e7d9111e11206c108c874` |
| First stage, unchanged | `4dce073bd925cda962f867a2928fbbbb051dec3bf6a90cbe1aa49cc00d1e85d3` |

The two files have the same structure but different input and output semantics. **Never substitute the second file for the desktop weights.** The study writes `0` for the unavailable edge estimate in the second-stage CSV. Activity there counts windows with a positive gain. Compare the aligned spectral and edit measurements across models.

## Outcome on new material

The candidate and screen were fixed in [5e48976](https://github.com/rexllz/hifi-curve/tree/5e48976) before scoring. Each [first-stage](../../docs/results/adaptive/revised-challenge.csv) and [second-stage](../../docs/results/adaptive/calibrated-challenge.csv) table contains 38 × 16 = 608 rows. Thirty recordings cleared the same −55 dB reference screen, yielding 450 degraded pairs. Both tables retain the low-correlation Opus 48 case on 634540 (zero lag, correlation 0.256).

| Band | Mean improvement over dry, 5 ms → two stages | Paired difference with 95% recording bootstrap interval | Recordings with positive difference | Better / small / worse, 5 ms → two stages | Worst change vs dry, 5 ms → two stages |
| --- | ---: | ---: | ---: | --- | ---: |
| 12–20 kHz | +1.23 → +1.94 pp | +0.707 [+0.134, +1.573] pp | 26/30 | 167 / 273 / 10 → 179 / 267 / 4 | −192.57 → −180.90 pp |
| 8–20 kHz | +1.44 → +1.62 pp | +0.183 [+0.073, +0.341] pp | 25/30 | 139 / 306 / 5 → 150 / 299 / 1 | −2.606 → −3.755 pp |

Both models produced zero new sample overs. On unencoded controls, each left 28/38 at the numerical floor and changed one by more than −60 dB. The largest edit fell from −54.45 to −56.63 dB. On weak-treble variants it fell from −39.36 to −41.74 dB.

**Keep the second stage experimental.** The worst 8–20 kHz loss deepened by 1.149 pp, exceeding the 1 pp limit. On 580329 at MP3 48 kb/s, the change went from −2.24 to −3.75 pp. Record 169171 also illustrates a risk shared by both versions. The reference has little energy at 12–20 kHz (−51.41 dB), so excess synthesized energy can produce very large relative errors. A smaller average error does not establish that listeners prefer the results. The panel is now spent for model selection. An independent test with fresh material would be needed for any revised candidate.

## Reproduce

Use a full checkout with history at `bb2caf2`, the [training prerequisites](../README.md#prepare-a-private-work-directory) and a fresh scratch directory. Use separate data and correction directories. The patch changes the meaning of the training targets. Keep this experiment isolated. Plain CPU builds can omit `--features gpu`.

```sh
root=$PWD
study="$root/training/studies"
work=$(mktemp -d /var/tmp/air-calibration.XXXXXXXX)
mkdir "$work/tree"
git archive bb2caf2 | tar -xf - -C "$work/tree"
cd "$work/tree"
git apply "$study/calibration.patch"
export CARGO_TARGET_DIR="$work/build"
cd training
cargo build --locked --release --features gpu --bins
bin="$CARGO_TARGET_DIR/release"
manifest="$root/model/adaptive/sources.txt"
"$bin/prepare" "$manifest" "$work/data" --download
for split in dev train
do
    "$bin/correction" "$manifest" "$work/data" "$work/delta" "$split"
    "$bin/calibrate" "$manifest" "$work/data" "$work/delta" "$split" learn
done
"$bin/fit" "$manifest" "$work/data" "$work/regular" --auto
"$bin/calibrate" "$manifest" "$work/data" "$work/delta" dev "$work/regular/best.f32le" 2 1 --bounded > "$work/dev.csv"
"$bin/summarize" "$manifest" dev "$root/docs/results/adaptive/revised-dev.csv" "$work/dev.csv"
```

The other three runs add `--dropout`, `--dropout --balanced` or `--dropout --weighted`. Use different run directories. Replace the checkpoint and all following arguments to `calibrate` with `boost`, `unity`, `reduce` or `oracle` for controls. The last two need a reference and reject audit recordings. Different GPUs, encoders and compilers may change the exact output.

To skip training, build the binaries as above and run only the following comparison with the published checkpoint.

```sh
panel="$root/model/adaptive/challenge.txt"
"$bin/prepare" "$panel" "$work/new" --download
"$bin/correction" "$panel" "$work/new" "$work/edits" audit
"$bin/evaluate" "$panel" "$work/new" audit bundled > "$work/first.csv"
"$bin/calibrate" "$panel" "$work/new" "$work/edits" audit "$study/calibrated.f32le" 2 1 --bounded > "$work/second.csv"
"$bin/summarize" "$panel" audit "$work/first.csv" "$work/second.csv"
```
