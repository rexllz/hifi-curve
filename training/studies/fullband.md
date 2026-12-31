# Can we help a compressed recording with no clear cutoff?

On [three film mixes](soundtracks.md), Air 2 and Film barely touched the four Opus settings. An audio stream can have real energy above 16 kHz and still contain encoding errors. This separate offline study tests changing the distribution of that energy. All comparisons use the decoded file as the baseline. There is no EQ, Air 2 or Film in this signal path.

## What the network predicts

Analyze stereo audio at 48 kHz with a 2,048-point Hann window and a 512-frame hop. Divide 8–20 kHz into twelve 1 kHz bands, then divide each into twelve slices. Inputs include the relative magnitudes, temporal and neighboring-band information, spectral shape and channel differences. Observe three hops into the future. A streaming implementation would need about 74.67 ms for this stage in isolation. There is no desktop timing claim.

- The [first experiment](fullband.patch) learns the log ratio of the reference and input magnitude fractions within each band and a separate encoded/clean score. Cap each log gain at ±0.33 in base two, before normalization.
- The [second experiment](severity.patch) learns a linear gain adjustment and a soft measure of the distance between the two normalized magnitude shapes. It also observes the transition region from 18 to 22 kHz. The adjustment range before normalization is −0.30 to +0.42. A large local error prediction is needed for the full change when gating is enabled.
- Require post-16 kHz energy of at least 1% of the 8–16 kHz energy and at least one millionth of overall analyzed energy. Bands without enough signal are skipped. Share gains across the stereo pair, normalize the total power of each 1 kHz band in that window, then overlap-add only the change. Limit the edit to the available sample headroom. Window overlap and this last step can change the measured output power. A missing band stays missing.

## Development results

Use the [original manifest](../../model/adaptive/sources.txt), training on 202 recordings and selecting checkpoints on 29 separate recordings. We use Opus at 48 and 96 kb/s, AAC at 160, Vorbis, AAC 96 followed by Opus 64, MP3 at 128 and three clean passes sampling different bands. The long recipe adds Opus 32 and extends only training recordings. Select a different band by a fixed schedule for each frame and condition. Exclude unreliable time alignment when fitting. The listening comparisons retain all cases, including suspect alignment.

Three training recordings had no usable bands in the short recipe and one in the long recipe. Empty files contribute no training rows. The short and long sets yielded 1,605,447 and 3,472,524 rows, with 171,194 development rows. Each experiment ran both recipes with plain fitting, dropout, dropout plus weighting and dropout plus balanced sampling. The balanced sampler caps each recording at eight batches. No short recording reached the cap. Those two short dropout fits repeated exactly for each experiment.

Each of the [16 fits](../../docs/results/adaptive/fullband-fits.csv) used 295,384 parameters and selected Vulkan after measuring both backends. There were 14 distinct checkpoint hashes. Each resume restored identical best weights. In the [256 epochs](../../docs/results/adaptive/fullband-epochs.csv), the trainer's historical “MAE” columns express 24 times the prediction error in these target units. They cannot be read as dB. The optimizer score is for checkpoint selection within a study. Compare the rendered audio separately.

The [64 comparisons](../../docs/results/adaptive/fullband-screen.csv) test four settings for each checkpoint. Open applies no confidence threshold. Soft, strong and strict use 0.65, 0.90 and 0.98 in the encoded experiment, then 0.10, 0.30 and 0.60 in the severity experiment. The gate also smooths and ramps the changes. Development includes 20 qualifying recordings with at least −55 dB relative energy at 12–20 kHz, 15 damaged versions each, 29 clean controls and 135 weak-treble variants. Positive numbers are reductions in normalized spectral magnitude error in percentage points (pp) against decoded audio.

| Approach, recipe and gate | Opus 48 / 96 at 12–20 kHz | Opus 48 / 96 at 8–20 kHz | Largest clean / weak edit |
| --- | ---: | ---: | ---: |
| Encoded, long plain, open | +1.409 / +0.558 | +0.860 / +0.252 | −40.17 / −80.68 dB |
| Encoded, long plain, strong | +0.366 / +0.177 | +0.270 / +0.091 | −65.81 / −91.29 dB |
| Severity, short plain, soft | +1.853 / +0.620 | +1.136 / +0.292 | −62.74 / −80.62 dB |
| **Severity, short plain, strong** | **+1.384 / +0.506** | **+0.903 / +0.260** | **−67.15 / −82.64 dB** |

## Frozen external check

Only two settings passed the development screen. Fix the more conservative **short plain severity model with strong gating**. Its largest clean edit was 4.41 dB lower than the soft setting's. Use [epoch 15](severity.f32le), SHA-256 `142c6ea5c3e3ac42581c884e12e24674b395d5fd9e226e98af64c8315bbe02c0`. This model is incompatible with the other checkpoints. Use only the patched experimental program.

Test once on the [37 new recordings](../../model/adaptive/treble.txt), excluding all earlier uploaders. See [source checks](../../model/adaptive/README.md#upper-band-shape-experiment). Do not use these files to train or select another version. Require all of the following before considering further playback work.

1. At least 20 references qualify under the same −55 dB rule. For both Opus bitrates and both bands require mean improvement of at least 0.25 pp and positive lower bounds from 10,000 recording bootstrap samples.
2. No loss of 1 pp or more in either band on any qualifying damaged case, including the other codecs and synthetic cutoffs.
3. Maximum relative RMS edit at most −60 dB on both clean controls and weak-treble variants. No new sample overs in any condition.

These limits are engineering checks. They cannot establish a listener preference, recover a lost master or validate a combined path with another model.

## External results

The frozen model passed this standalone test. **32 of 37 recordings** had enough reference treble. These are mostly short musical and percussive sounds. The [592 measurements](../../docs/results/adaptive/severity-treble.csv) include all 37 clean controls, 480 qualifying damaged versions and 75 weak-treble variants.

| Condition | Band | Mean change [recording bootstrap interval] | Median change | Improved / small / worse |
| --- | --- | ---: | ---: | ---: |
| Opus 48 kb/s | 12–20 kHz | +1.268 [+0.919, +1.607] pp | +1.44 pp | 20 / 12 / 0 |
| Opus 48 kb/s | 8–20 kHz | +0.766 [+0.546, +0.988] pp | +0.74 pp | 13 / 19 / 0 |
| Opus 96 kb/s | 12–20 kHz | +0.716 [+0.474, +0.966] pp | +0.57 pp | 11 / 21 / 0 |
| Opus 96 kb/s | 8–20 kHz | +0.295 [+0.169, +0.431] pp | +0.17 pp | 4 / 28 / 0 |
| All 15 | 12–20 kHz | +0.138 [+0.097, +0.178] pp | 0.00 pp | 31 / 449 / 0 |
| All 15 | 8–20 kHz | +0.074 [+0.051, +0.098] pp | 0.00 pp | 17 / 463 / 0 |

Changes below 1 pp in either direction count as small. The largest losses were 0.12 and 0.18 pp, respectively. Of the clean controls, 36 were at the numerical floor and the largest edit was −70.00 dB. The largest weak-treble edit was −82.21 dB. There were no new sample overs. Most encodes other than Opus changed very little. This is a narrow improvement.

The study and decision rule were frozen at `9bd8888`. Rebuilding the earlier 495 references with the stricter preparation tool reproduced every clean excerpt. Repeating extraction and fitting gave the same selected weights and development scores on this host. Repeating the external comparison with three and six workers produced identical reports.

## Rechecking the earlier panels

The same checkpoint and gate gave a less encouraging result on the earlier 209 external recordings. This [retrospective check](../../docs/results/adaptive/severity-regression.csv) includes 158 qualifying recordings × 15 conditions. At 12–20 kHz Opus 48 and 96 improved on average by 1.550 and 0.628 pp. Eight cases worsened by at least 1 pp, including some plucked strings, bells and glass. The largest loss was 3.72 pp. At 8–20 kHz the means were +0.917 and +0.240 pp and five cases worsened by at least 1 pp. One unencoded recording changed by more than −60 dB, at −59.59 dB.

**Keep this checkpoint offline.** The smaller panel missed real failure cases. The 209 recordings are the concatenation of the supplementary, independent, challenge and context manifests, in that order. Reuse the external comparison commands below with this concatenated panel to repeat the check.

The [follow-up study](distribution.md) addresses narrow harmonic peaks with two new targets and a separate instrument check.

## Reproduce

Use a full Git checkout with `116457c` and the [training prerequisites](../README.md). Keep current preparation and statistics tools for the format checks, short external clips and per-condition intervals. Apply the study patches in a separate directory. Omit the second patch to test the encoded approach.

```sh
root=$PWD
study="$root/training/studies"
box=$(mktemp -d /var/tmp/air-shape.XXXXXXXX)
mkdir "$box/tree"
export CARGO_TARGET_DIR="$box/current"
cargo build --manifest-path training/Cargo.toml --locked --release --bin prepare --bin summarize
current="$CARGO_TARGET_DIR/release"
git archive 116457c | tar -xf - -C "$box/tree"
cd "$box/tree"
git apply "$study/fullband.patch"
git apply "$study/severity.patch"
export CARGO_TARGET_DIR="$box/experimental"
cd training
cargo build --release --locked --features gpu --bin extract --bin fit --bin shape
bin="$CARGO_TARGET_DIR/release"
export RAYON_NUM_THREADS=8
manifest="$root/model/adaptive/sources.txt"
"$current/prepare" "$manifest" "$box/data" --download
"$bin/extract" "$manifest" "$box/data"
"$bin/fit" "$manifest" "$box/data" "$box/run" --auto
"$bin/fit" "$manifest" "$box/data" "$box/run" --auto --resume
"$bin/shape" "$manifest" "$box/data" dev "$box/run/best.f32le" --all > "$box/dev.csv"
```

Use a separate data directory and add `--extended --varied` to `prepare` for the long recipe. The optional fit flags are `--dropout`, `--dropout --weighted` and `--dropout --balanced`. Different drivers and compiler builds may change the exact weights.

To score the frozen severity checkpoint, skip extraction and training. Only the strong setting enters the external comparison. The `qualified_pct` column describes eligible analysis windows, not the size or audibility of an edit.

```sh
panel="$root/model/adaptive/treble.txt"
"$current/prepare" "$panel" "$box/external" --download
"$bin/shape" "$panel" "$box/external" audit "$study/severity.f32le" --all |
    awk -F, 'NR == 1 || $7 == "strong"' > "$box/strong.csv"
"$current/summarize" "$panel" audit --cases "$box/strong.csv"
```
