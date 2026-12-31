# Can a smaller network preserve the full-band result?

A previous [damage detector](detector.md) can veto treble edits in compressed audio with high-frequency content left. Its separate shaper runs up to twelve times per analysis hop. Here we try three smaller shapers and teach half the fits from the frozen network. This experiment never modifies desktop playback.

## Training

Keep the [previous detector](detector.f32le) fixed at 295,384 parameters. The shaper takes the same 256 features, uses three hidden layers and predicts 24 values. Widths 64, 128 and 192 give 26,328, 69,016 and 128,088 coefficients, respectively. Smaller parameter counts alone do not establish a playback speedup.

- **Raw** uses the existing Guarded projection targets. Both short and extended runs exactly reproduced all 231 feature files from the earlier extraction, including the empty ones.
- **Soft** averages each training target with the [frozen shaper](shaper.f32le) prediction. Clamp the teacher's first twelve outputs to [−1, 1] and pass its other twelve through a sigmoid before averaging. Development labels are byte-identical to Raw. The teacher and students use the same 202 training recordings.
- **Short** uses the original preparation. **Long** uses the extended, varied preparation. They provide 1,805,919 and 3,858,999 training rows. Each uses the same 192,680 development rows from 29 recordings.

Train every combination with plain fitting, dropout and dropout plus weighting. All [36 runs](../../docs/results/adaptive/compact-fits.csv) selected Vulkan after timing both devices. Each completed 16 epochs and reproduced the selected checkpoint from saved state. See [576 epoch records](../../docs/results/adaptive/compact-epochs.csv). Elapsed times are measured on a shared machine and are unsuitable for cross-machine speed comparisons.

## Playback checks on the development set

Each renderer uses the detector's local support, attack checks and a smoothed damage score. The Light setting reproduces the earlier detector result exactly. The other settings add tests of the measured spectrum. The drop is the power difference between 16–20 and 20.4–21.6 kHz. Treble level is 12–20 kHz power relative to total power. Values below are in dB except the detector threshold. A range with an arrow gives the endpoints of a linear ramp. The budget limits only the proposed change.

| Setting | Detector | Drop, off → full | Treble, off → full | Treble, full → off | Extra power budget |
| --- | ---: | ---: | ---: | ---: | ---: |
| Light | 0.35 | — | — | — | — |
| Tail | 0.35 | 12 → 22 | — | — | −30 |
| Range | 0.35 | 12 → 22 | −60 → −54 | −12 → −4 | −35 |
| Narrow | 0.35 | 20 → 30 | −48 → −36 | −16 → −8 | −40 |
| Medium | 0.55 | 20 → 30 | −48 → −36 | −16 → −8 | −40 |

Use a factor of 1.35 for each row and 1.65 for its `-plus` version. Check the original four Narrow and Medium settings, then the larger set on the same development panel. Results for the overlapping settings matched exactly on the first five shapers and the teacher. These are correlated comparisons. They cannot establish generalization.

## Decision

Apply the earlier threshold of at least 0.25 percentage points (pp) mean reduction in normalized magnitude error against decoded Opus at **both** 48 and 96 kb/s in **each** of 12–20 and 8–20 kHz. Twenty recordings have enough reference treble to score. Reject losses of at least 1 pp on any of their 300 damaged variants in either band and any new sample overs. Require the largest edit on the 29 unencoded and 135 weak-treble controls to stay at or below −65 dB relative RMS. Prefer −70 dB, then fewer shaper coefficients, then the highest minimum of the four Opus means.

**No compact candidate qualifies.** Of 360 settings, 72 passed the control limits. None reached 0.25 pp on all four means. There were no new overs or losses of at least 1 pp. The [screen](../../docs/results/adaptive/compact-screen.csv) includes ten additional teacher settings for comparison.

| Shaper, Light setting | 48 kb/s, 12–20 | 96 kb/s, 12–20 | 48 kb/s, 8–20 | 96 kb/s, 8–20 | Largest clean edit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Frozen teacher | +0.739 | +0.475 | +0.529 | +0.253 | −71.09 dB |
| 192, raw short, plain | +0.736 | +0.468 | +0.513 | +0.240 | −65.44 dB |
| 192, soft short, plain | +0.737 | +0.468 | +0.513 | +0.240 | −67.24 dB |
| 192, soft long, plain | +0.768 | +0.478 | +0.544 | +0.241 | −64.73 dB |

The differences near the threshold are small. They have no established audible significance. Even the one passing teacher setting previously failed its [external controls](detector.md#outcome). Stop at development and keep these fits out of the installer.

## Reproduce

Use a separate checkout of `116457c`. Apply `fullband.patch`, `severity.patch`, `distribution.patch`, `transient.patch` and `detector.patch` in that order as in [the detector study](detector.md#reproduce). Finally apply [compact.patch](compact.patch), SHA-256 `c9d0ff87274b81d0725f3b97d2d2e282ccc05e847113f167875f0a562d04ef81`. Run from its `training/` directory. Use absolute paths for `study`, `manifest`, a fresh scratch directory `box` and two [prepared data directories](../README.md#compare-more-training-audio-and-a-longer-prediction-window) `short` and `long`. Use `RAYON_NUM_THREADS=7` for the fitting comparison. Omit `gpu,` for CPU-only training.

```sh
flags=gpu,guarded,projection
cargo build --release --locked --features "$flags,small" --bin extract --bin distill --bin shape
bin="$PWD/target/release"
for term in short long
do
    original="$short"
    if [ "$term" = long ]; then original="$long"; fi
    a="$box/raw-$term"
    b="$box/soft-$term"
    mkdir "$a" "$b"
    ln -s "$original/pairs" "$a/pairs"
    ln -s "$original/pairs" "$b/pairs"
    "$bin/extract" "$manifest" "$a"
    "$bin/distill" "$manifest" "$a" "$b" "$study/shaper.f32le"
done
```

For each fit set `width` to `small`, `medium` or `large`. Set `data` to the matching prepared training directory and `out` to a fresh fit directory. The following example uses `weighted`. For `dropout` omit `--weighted`, and for `regular` omit both modifiers.

```sh
cargo test --release --locked --features "$flags,$width" --bin fit --bin distill --bin shape
cargo build --release --locked --features "$flags,$width" --bin fit
"$bin/fit" "$manifest" "$data" "$out" --auto --dropout --weighted
"$bin/fit" "$manifest" "$data" "$out" --auto --dropout --weighted --resume
"$bin/shape" "$manifest" "$data" dev "$out/best.f32le" "$study/detector.f32le" --all > "$out/dev.csv"
```

Expect 4,640 data rows per fit. For the ten reference settings replace `"$out/best.f32le"` with `"$study/shaper.f32le"`. Compare the same recordings, condition and decoded errors for each setting before aggregation.
