# Protecting narrow harmonics during a full-band edit

The [first shape study](fullband.md#rechecking-the-earlier-panels) reduced spectral error on some Opus files with plenty of treble left. It also changed glass, bells and plucks for the worse. Here we test a change to the learning target and require evidence of diffuse energy before editing a band. This is a separate **offline experiment**. No desktop session or web player loads these weights.

## Two ways to represent a change

Keep the same 2,048-frame analysis, 512-frame hop, input features, three future hops and 295,384-parameter network. Split a 1 kHz band into twelve slices. Normalize the vector of input slice magnitudes to unit length.

1. **Distribution** predicts twice the difference between that vector and its normalized clean counterpart, limited to [−1, 1]. This avoids teaching the network a large ratio when the input is very quiet.
2. **Projection** describes what a shared gain can do to both channels within a slice. Take a dot product across both channels' bin magnitudes with the clean reference and divide by the observed slice magnitude and the clean band magnitude. Normalize the resulting vector across slices. Keep the input target when there is very little common support. Then teach the same bounded difference as above.

Both also learn how far the reference target is from the input. Convert a predicted difference back to a gain with a denominator floor of 0.05. Cap the adjustment between −0.30 and +0.42 before normalizing band power. Attenuate the adjustment near strong narrow peaks. In a band with at most 40% effective bin participation, or with at least 30% of power in one bin, apply no adjustment at all. Ramp to full support at 68% participation and 10% peak share. Participation is the squared sum of bin magnitudes divided by the product of bin count and total power. Apply the same coefficient to both channels.

## Development and selection

Reuse the [data and recipes](fullband.md#development-results) with exactly the same 202 training recordings, 29 development recordings and row counts. Only the targets and rendering policy change. Each fit selected Vulkan by measurement and restored the same checkpoint on resume. The [16 fits](../../docs/results/adaptive/distribution-fits.csv) gave 14 distinct checkpoints. In both experiments short dropout and short balanced dropout coincide. The [256 epoch scores](../../docs/results/adaptive/distribution-epochs.csv) use the same scaled error units as before.

The [64 comparisons](../../docs/results/adaptive/distribution-screen.csv) apply the four severity gates. Require the following on the development recordings.

- For each of Opus 48 and 96 kb/s, reduce normalized magnitude error by at least 0.25 percentage points (pp) on average in both 12–20 and 8–20 kHz.
- No loss of 1 pp or more in either band among all 300 qualifying damaged examples. No new sample overs.
- Largest RMS edit relative to input at or below −60 dB on both 29 clean and 135 weak-treble controls.
- Among passing checkpoints and settings, choose the smallest maximum change to an unencoded recording.

Fifteen settings passed, including repeats. The selected [projection network](distribution.f32le) is from the short recipe with dropout and weighting at epoch 14. The soft gate gave Opus 48 / 96 means of +1.045 / +0.486 pp at 12–20 kHz, and +0.648 / +0.258 pp at 8–20 kHz. Across codecs the improvements were smaller, +0.108 and +0.065 pp. The largest changes on clean and weak controls were −66.34 and −86.27 dB. These values guided the choice of model. The MIT-licensed weight file has SHA-256 `1c068fca6de4973760ea68cc291ced2dd9b78d71e3e8d1b61531e5992aab722f`.

## What a promotion would require

Compare this single setting against decoded audio, in isolation, without EQ or the existing Air models. The 264 earlier test, reserve and audit recordings and the 37 [treble recordings](../../model/adaptive/treble.txt) are retrospective checks. The 69 [isolated instrument recordings](../../model/adaptive/README.md#separate-instrument-check) check individual notes, harmonics, decays and percussion. They have no role in fitting or checkpoint selection. The instruments share players and rooms, and are a stress test for failures. We cannot generalize their results to 69 independent albums.

Require both Opus means to stay positive in both bands on each panel, with no loss of 1 pp or more on any qualifying damaged example, no new sample overs, and all clean and weak controls at or below −60 dB. A passing offline result would still need a streaming comparison against Film and listening tests.

## External check

We froze the selection in `c8c3a67`. The patched tree reproduced the original development report byte for byte. Positive values below indicate lower error against the clean reference, in percentage points. Each ratio in the two Opus columns gives the 12–20 / 8–20 kHz result. Counts in the last column compare each eligible damaged recording to decoded audio at 12–20 kHz. The middle group changed by less than 1 pp.

| Panel | Eligible | Opus 48 | Opus 96 | All variants, better / small / worse |
| --- | ---: | ---: | ---: | ---: |
| [Earlier recordings](../../docs/results/adaptive/distribution-recheck.csv) | 196 / 264 | +1.045 / +0.622 | +0.546 / +0.253 | 149 / 2,790 / 1 |
| [Treble](../../docs/results/adaptive/distribution-treble.csv) | 32 / 37 | +0.942 / +0.539 | +0.619 / +0.289 | 23 / 457 / 0 |
| [Instruments](../../docs/results/adaptive/distribution-instruments.csv) | 60 / 69 | +1.310 / +0.943 | +0.815 / +0.583 | 68 / 831 / 1 |

All 69 unencoded instrument tests stayed at the numerical floor. Two earlier unencoded clips changed by more than −60 dB. The largest was −57.71 dB. The largest weak-control edit was −75.14 dB. There were no new sample overs. Across all encodings, the median effect in each panel was zero to two decimal places. The mean improvements over all 15 conditions at 12–20 kHz were 0.113, 0.109 and 0.149 pp.

**Keep the projection model offline.** Glass tinkles lost 1.93 pp and a balloon pop lost 1.98 pp at 12–20 kHz, both at Opus 96. The balloon also lost 1.05 pp at 8–20 kHz. Both had zero estimated time offset. We retained 3, 0 and 13 cases flagged by the sparse alignment check across the three panels. Omitting flagged Opus cases on the instrument panel leaves 53 examples at 48 kb/s and 57 at 96 kb/s, with 12–20 kHz means of +1.327 and +0.789 pp. This sensitivity check preserves both failures.

## Reproduce

Follow the [first study](fullband.md#reproduce), applying [distribution.patch](distribution.patch) just after `severity.patch`. This also adds the manifest reader for the instrument check. Use `--features gpu,projection` to train the projection target. Use `--features gpu` for the first target. The frozen weights work in either renderer. For the external checks, keep the current preparation and summary binaries and replace the previous panel step with the following. Reuse cached PCM only when its source and recipe match.

```sh
{
    awk '$1=="test" || $1=="reserve" {$1="audit"; print}' "$root/model/adaptive/sources.txt"
    for name in supplementary independent challenge context; do
        cat "$root/model/adaptive/$name.txt"
    done
} > "$box/recheck.txt"
for name in recheck treble instruments; do
    panel="$root/model/adaptive/$name.txt"
    if [ "$name" = recheck ]; then panel="$box/recheck.txt"; fi
    "$current/prepare" "$panel" "$box/$name" --download
    "$bin/shape" "$panel" "$box/$name" audit "$study/distribution.f32le" --all |
        awk -F, 'NR == 1 || $7 == "soft"' > "$box/$name.csv"
    "$current/summarize" "$panel" audit --cases "$box/$name.csv"
done
```
