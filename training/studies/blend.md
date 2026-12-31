# Can two Film estimates agree on a safer edit?

This is an offline comparison. It leaves [Film](context.md) unchanged. The candidate uses the current Film model and one additional set of 295,384 weights. Both models receive exactly the same input features. They can disagree about how much of the original Air 2 addition to keep. This design would require more processing but no extra future audio.

## Candidate

Use the [balanced Original fit](protected.md), which had the smallest worst mean regression among the 12 alternatives in that study. Retain the common gain cap of 1.5 and confidence penalty of 1. Both models predict gains on the correction alone. Combine them per band **before** the existing power limit.

The [screen](../../docs/results/adaptive/blend-screen.csv) compares the minimum, geometric mean, arithmetic mean, 25% new and 75% existing, 75% smaller and 25% larger, and a ceiling of 0.5 dB above the existing gain. Standalone results reproduced both reference CSV files exactly.

Apply the [cross-fitting criteria](crossfit.md#development-decision). Additionally require improvements of at least 1.00 and 0.35 percentage points (pp) over Film on the 120 filtered cases at 12–20 and 8–20 kHz. Allow at most four and one losses of 1 pp or more, respectively, relative to decoded audio in those cases. Rank passing rules by the smaller change in the two ordinary means, breaking ties with the smaller improvement in the filtered means.

Three rules passed. **Test only `lower`, giving the smaller prediction three times the influence of the larger one.** The original control maximum changed from −43.33 to −42.90 dB. At 12–20 kHz the 300 ordinary gains averaged +4.564 pp against +4.536 for Film. At 8–20 kHz they averaged +2.316 against +2.324. On the 120 filtered cases the means were +7.444 and +4.627 vs +5.070 and +3.840. Counts of losses of 1 pp or more fell from 8 to 2 and from 3 to 0 respectively. A higher gain means a smaller magnitude error.

## External decision rule

Use the [earlier 264 recordings, 37 bright recordings and 69 instruments](distribution.md#reproduce). They have been used in other evaluations, so they are regression checks. Evaluate the usual 16 conditions and a separate group of six previously untested aligned low-pass conditions on each original. Use 8.1, 9.75, 11.2, 12.6, 14 and 15.8 kHz with 161, 321, 513, 161, 321 and 513 taps, respectively. Keep the reference threshold of −55 dB at 12–20 kHz for both error bands. Resample whole recordings together with all their conditions for paired intervals.

- For each of the first two panels, require nonnegative mean differences from Film in each band on ordinary damaged inputs. On the six new filters require positive paired 95% lower bounds for each band.
- In each of the three panels and each group require no additional losses of 1 pp or more vs the input, no worsening above 1 pp in the largest loss, and no new sample overs. Require no extra unencoded edits above −60 dB relative RMS and no increase over 0.5 dB in the largest clean or weak-reference edit. Check the instrument panel for adverse effects even where normalized averages are uninformative.

Keep the current model if any check fails. A pass would still require real-time parity, cost, film material and listening checks.

## External results

**Keep Film unchanged.** We fixed the decision in `cb76ba9` and evaluated only the selected rule. The earlier Film render was reproduced on all 5,920 ordinary cases, including the controls. The comparison checks frame count, alignment, reference level and dry error per recording and condition before computing paired changes. See the [full breakdown](../../docs/results/adaptive/blend-check.csv). Each row below shows the change in gain against Film, in percentage points, with a 95% interval from 10,000 paired draws of whole recordings. The final column counts losses of at least 1 pp relative to the input at 12–20 kHz.

| Panel and reports | Group | 12–20 kHz | 8–20 kHz | Losses, Film → blend |
| --- | --- | ---: | ---: | ---: |
| Earlier 196/264, [Film](../../docs/results/adaptive/blend-prior-recheck.csv) · [blend](../../docs/results/adaptive/blend-lower-recheck.csv) | Ordinary | +0.055 [−0.003, +0.146] | +0.003 [−0.008, +0.016] | 84 → 78 |
| | Six filters | +0.873 [+0.371, +1.581] | +0.237 [+0.130, +0.381] | 41 → 23 |
| Treble 32/37, [Film](../../docs/results/adaptive/blend-prior-treble.csv) · [blend](../../docs/results/adaptive/blend-lower-treble.csv) | Ordinary | +0.002 [−0.019, +0.024] | −0.011 [−0.018, −0.004] | 12 → 13 |
| | Six filters | +0.600 [+0.127, +1.203] | +0.127 [+0.046, +0.231] | 10 → 6 |
| Instruments 60/69, [Film](../../docs/results/adaptive/blend-prior-instruments.csv) · [blend](../../docs/results/adaptive/blend-lower-instruments.csv) | Ordinary | −0.065 [−0.119, −0.026] | −0.036 [−0.056, −0.018] | 3 → 2 |
| | Six filters | −0.022 [−0.151, +0.113] | +0.013 [−0.075, +0.114] | 4 → 2 |

The blend improved the two filtered means on each of the first two panels. The largest loss fell from 376.24 to 166.60 pp in the earlier filtered panel. Such large relative errors can occur with extremely little reference energy. The ordinary treble panel lost ground in the broader band and had one extra 12–20 kHz loss. The ordinary instrument panel regressed in both averages. No new sample overs occurred, and the count of unencoded edits above −60 dB was unchanged. The magnitude of every paired median was below 0.001 pp. These checks cannot establish an audible improvement.

## Reproduce

Follow [the protected build](protected.md#reproduce) and apply [blend.patch](blend.patch) last. Use a fresh build tree at `4818346`. To reproduce the fixed comparison no training is required. Provide the data and manifest using [the external panel instructions](distribution.md#reproduce). Use a new correction directory per panel. With `study` pointing to the current study directory, run these commands from the patched training directory.

```sh
cargo test --locked --release --bin calibrate --bin correction
cargo build --locked --release --bin calibrate --bin correction
bin="$PWD/target/release"
"$bin/correction" "$manifest" "$data" "$cache" audit
"$bin/calibrate" "$manifest" "$data" "$cache" audit "$study/context.f32le" 1.5 1 --bounded > old.csv
"$bin/calibrate" "$manifest" "$data" "$cache" audit "$study/context.f32le" 1.5 1 --bounded "$study/blend.f32le" lower > new.csv
# Use summarize from the current unpatched training workspace.
"$current/summarize" "$manifest" audit --paired-cuts old.csv new.csv
```

Use `dev` in place of `audit` and the original training manifest to reproduce the development comparison. Each data row with a condition beginning with `test` belongs to the external low-pass group. A condition beginning with `cut` belongs to the development low-pass group. All other conditions are the ordinary panel. For development the rule names are `min`, `geometric`, `mean`, `quarter`, `lower` and `ceiling`. The additional [weights](blend.f32le) are for research only. Their SHA-256 is `ba873227908ae2a332de6f1c96120e669c172252ef0619bef7e6a73259f0d466`.
