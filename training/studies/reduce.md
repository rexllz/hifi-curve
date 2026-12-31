# Learning when to reduce the Film correction

The [earlier blend](blend.md) reduced some large errors on low-pass inputs but also changed ordinary and bright recordings for the worse. Here we try a stricter rule. A final network can only reduce each already bounded Film correction. It has no access to the original recording at playback time. The original signal stays at unity. The study is offline.

## Method

Keep both existing stages, analysis windows and delays. The new estimator runs only on frames where Film has evidence for a correction. It uses three hidden layers of width 128 and 69,016 parameters. As with Film, the input has 256 values. Reuse 12 of the 16 summary slots for proposed per-band multipliers in 8–20 kHz, subtracting 0.75 from each. The band measurements and future context remain available.

A teacher with the aligned reference measures squared magnitude error on the same [time and frequency grid](context.md#method) as Film. Use [out-of-fold edits](crossfit.md) for the 202 training recordings. For each window and band, sample a multiplier independently from 0.25, 0.50, 0.75, 1.00, 1.25 and 1.50 with a deterministic sequence. The teacher considers only multipliers up to the proposal. Neither the proposal generator nor the playback features see a codec name or recording identity.

The first twelve targets give the fraction to remove to reach the smallest error on that grid. The second twelve give a normalized risk. Define *extra* as error at the proposed multiplier minus dry error, *best* as the smallest error minus dry error and *spent* as the proposed correction power plus a small floor.

| Target | Risk before clamping to [0, 1] |
| --- | --- |
| Harm | extra / spent |
| Regret | (extra − best) / spent |
| Signed | 0.5 + 0.5 × extra / spent |

Unencoded controls request full removal and maximal risk, repeated eight times in training. Both targets fade to zero when proposed power falls below 10⁻¹⁰ of input power. Use Harm for validation across all three teachers. The 258,058 development rows are identical across runs. The fitter uses 2,868,426 training rows, or 2,242,879 with a per-recording cap. Each teacher gets plain, dropout, weighted dropout, and balanced weighted dropout runs.

At playback the estimator sees the actual Film multipliers after the power cap. Multiply its predicted removal fraction by the positive part of `(risk − threshold) / (1 − threshold)`, then reduce the Film addition by that fraction. Clamp both factors to [0, 1]. The correction in a particular time-frequency bin cannot grow. Overlap, phase and the remaining signal mean this property does not guarantee a lower time-domain error or better sound.

## Development decision

Use 0, 0.25, 0.50 and 0.75 thresholds on each fit. Apply the [cross-fitting criteria](crossfit.md#development-decision) with tighter controls. Allow only a 0.1 dB increase on each of the three largest control edits. Allow at most a 0.05 percentage point (pp) change for the worse in either worst ordinary case. No new sample overs or increase in counts of losses of 1 pp or more. In both bands keep ordinary mean reductions in error within 0.03 pp of Film or better. Require at least +0.50 and +0.15 pp over Film for the 120 extra filters in 12–20 and 8–20 kHz and no worse minimum. Rank passing settings by their lower ordinary mean change, then lower filtered mean change.

See all [fits](../../docs/results/adaptive/reduce-fits.csv), [epoch logs](../../docs/results/adaptive/reduce-epochs.csv) and [development comparisons](../../docs/results/adaptive/reduce-screen.csv). All twelve runs selected Vulkan after measuring CPU and GPU. Each restored its checkpoint and metrics from saved state after 16 epochs.

Twelve of 48 settings qualified. Select only the **[plain Signed model](reduce.f32le), epoch 9, threshold 0.25**, SHA-256 `8554aa6473ad23790642a4d4eac030c8297d03601ef01e0eec1fa4dc53774b4c`. On 300 ordinary examples the two mean gains changed from 4.536 to 4.534 pp and from 2.324 to 2.320. The two filtered means rose from 5.070 to 5.859 and from 3.840 to 4.082. The worst filtered loss at 12–20 kHz fell from 46.36 to 31.45 pp. Seven losses of 1 pp or more remain in that band even on these development filters. The largest unencoded edit decreased from −43.33 to −43.34 dB relative RMS.

A separate run with the six external test conditions enabled regenerated the Signed teacher's 231 training and development feature files. All feature and label bytes, the selected checkpoint restored from optimizer state and all 638 development comparison rows matched. The same build also reproduced all 8,140 Film baseline rows.

## External check

Apply the [blend regression criteria](blend.md#external-decision-rule) unchanged on the 264 earlier recordings, 37 additional bright recordings and 69 instruments. Score just the chosen model and threshold. Compare against the published Film rows for 16 normal conditions, including the unencoded control, and six filters per recording. Use 10,000 paired resamples of whole recordings for each interval. These are reused stress tests. A pass would still require fresh independent evidence, listening and streaming checks.

## Outcome

**Keep Film unchanged.** A model that can only subtract from the proposed edit still made some recordings worse. Each cell shows the change in mean error reduction compared with Film, in percentage points, followed by its 95% paired interval. Positive favors the candidate. Cases with little reference energy are kept for the control checks and excluded from these means.

| Recordings | Ordinary 12–20 kHz | Ordinary 8–20 kHz | Six filters 12–20 kHz | Six filters 8–20 kHz |
| --- | ---: | ---: | ---: | ---: |
| [264 earlier](../../docs/results/adaptive/reduce-recheck.csv) | +0.005 [−0.015, +0.038] | −0.004 [−0.009, +0.002] | +0.287 [+0.105, +0.549] | +0.067 [+0.034, +0.109] |
| [37 bright](../../docs/results/adaptive/reduce-treble.csv) | −0.015 [−0.040, +0.007] | −0.007 [−0.013, −0.001] | +0.157 [+0.024, +0.323] | +0.025 [−0.002, +0.063] |
| [69 instruments](../../docs/results/adaptive/reduce-instruments.csv) | −0.020 [−0.046, +0.002] | −0.016 [−0.031, −0.004] | −0.010 [−0.090, +0.073] | −0.011 [−0.055, +0.032] |

The [complete paired results](../../docs/results/adaptive/reduce-check.csv) cover 8,140 aligned renders. One useful effect was a reduction in the largest 12–20 kHz loss on the earlier filtered examples, from 376.24 to 263.80 pp against the damaged input. This still leaves a very large error. In ordinary conditions the broader band missed the mean requirement on both of the first two panels. The bright panel also missed the lower bound on filtered examples. The instrument results give little support for a general improvement.

No additional sample overs or unencoded edits above −60 dB relative RMS appeared. The largest control edits still reached −37.72 and −44.36 dB on the first two panels. Reducing the correction sometimes discards useful detail. These data give no reason to add a third network to playback.

## Reproduce

Use the [cross-fitting preparation](crossfit.md#reproduce) through first-stage training. For the second tree apply [reduce.patch](reduce.patch) after `calibration.patch`, `context.patch` and `crossfit.patch` on `4818346`. Its SHA-256 is `ef6cbdac1b9e20757b4451d48e5349e37a11027c976ecdda7262cd5c529361c9`. Rebuild the correction tool from the patched tree, then generate train and dev corrections as in the cross-fitting preparation. Use a separate directory per teacher. The shared development set uses the normal first-stage checkpoint. No dev or audit examples enter training.

```sh
cargo test --release --locked --features gpu,checker --lib --bin calibrate --bin correction --bin fit
cargo build --release --locked --features gpu,checker --bin calibrate --bin correction --bin fit
bin="$PWD/target/release"
teacher=signed
dir="$box/$teacher"
mkdir "$dir"
ln -s "$box/data/pairs" "$dir/pairs"
for split in dev train
do
    "$bin/calibrate" "$manifest" "$dir" "$box/edits" "$split" "$teacher"
done
out="$dir/regular"
"$bin/fit" "$manifest" "$dir" "$out" --auto
"$bin/fit" "$manifest" "$dir" "$out" --auto --resume
"$bin/calibrate" "$manifest" "$dir" "$box/edits" dev "$study/context.f32le" 1.5 1 --bounded "$out/best.f32le" 0.25 > "$out/dev.csv"
```

Use `harm`, `regret` or `signed`. Regular uses no additional flags. Dropout adds `--dropout`, weighted adds `--weighted` to dropout, and balanced adds `--balanced` to weighted. The reference build used `RAYON_NUM_THREADS=7` and the GPU feature. CPU-only fitting can use `--features checker`. Check the 638 rows for each setting. Use each [existing audit panel](distribution.md#external-check) in turn for `panel` and `data` below with a fresh `cache`. Use `summarize` from the current unpatched training workspace.

```sh
"$bin/correction" "$panel" "$data" "$cache" audit
"$bin/calibrate" "$panel" "$data" "$cache" audit "$study/context.f32le" 1.5 1 --bounded > old.csv
"$bin/calibrate" "$panel" "$data" "$cache" audit "$study/context.f32le" 1.5 1 --bounded "$study/reduce.f32le" 0.25 > new.csv
"$current/summarize" "$panel" audit --paired-cuts old.csv new.csv
```
