# Does the second stage cope with an unfamiliar first stage?

The deployed [Film trial](context.md) learns how to adjust an existing correction. The first stage has seen the training recordings. Try giving the second stage corrections from five different networks, each trained without the recording it is processing. This is an offline experiment. **Keep the current Film weights.** The stronger results on filtered audio came with bigger changes to an unencoded control.

## Data flow

1. Number the 202 training recordings from zero in manifest order. For each remainder modulo five, leave out the 40 or 41 recordings with that remainder. Train a fresh first stage with dropout on the other 161 or 162. Select its epoch on the same 29 development recordings each time. The lists are disjoint by source ID and SHA-256. This split does not guarantee different performers or acoustics.
2. For each training recording, generate first-stage corrections using its held-out model. For development, generate corrections using the fixed desktop Air 2 network. This tests the actual deployment pairing. The development recordings influence checkpoint selection, so this experiment cannot estimate generalization by itself.
3. Include the usual 16 conditions. Add four aligned low-pass versions **in training** per recording. Each source hash picks a cutoff in 50 Hz steps from one of four adjoining ranges starting at 7,500, 9,500, 11,500 and 13,500 Hz, and 97, 193 or 385 taps. The symmetric Hann-windowed sinc has unity gain at DC. This simulates missing bandwidth without an encoder.
4. Use only the usual 258,058 windows from the development recordings for scoring training epochs. For playback comparisons also render six **additional** filtered versions per development recording with 257 taps at 8.5, 9, 10.5, 12, 13.5 and 15 kHz. Some cutoffs overlap the training ranges. All six use a different filter length. The synthetic signals and the ordinary codec test answer different questions.

### Second-stage teachers

Keep Film's 2,048-frame window, four future hops, input features and rendering rules. Every original has a target of zero gain and zero confidence. Repeat such rows eight times in training. Clean samples for which Air 2 made no edit generate no training row.

- **Plain** finds the best gain on a grid from 0 to 2 per band. This produces 2,868,426 training rows.
- **Risk** repeats each non-control row 2, 4 or 7 times if a unit correction increases squared magnitude error by over 2%, 10% or 50% of the reference power in either high band. This produces 3,724,080 rows.
- **Asymmetric** caps the target gain by the square root of reference power divided by added power. It also reduces confidence where the addition exceeds twice the reference power. It uses the plain row count.

Try four fits per teacher. Regular uses the original schedule. Weighted enables dropout and weighting. Balanced enables dropout and per-recording subsampling. Wide-weighted uses the larger 669,208-parameter network with dropout and weighting. All [17 checkpoints](../../docs/results/adaptive/crossfit-fits.csv) were distinct, selected Vulkan after probing CPU performance, and passed a restore check. The first-stage and second-stage scores have different units. See [272 epochs](../../docs/results/adaptive/crossfit-epochs.csv).

## Development decision

Use a 1.5 gain cap, confidence penalty 1 and the original bounded renderer throughout. Check all 638 aligned outputs per candidate. The current Film checkpoint reproduced the 464 original rows. Of the 29 recordings, 20 have enough 12–20 kHz energy (at least −55 dB relative to the reference) to score normalized errors. The others are controls for unwanted changes.

Reject new sample overs. Allow at most a 0.5 dB increase in the largest edit on each of the 29 originals, the 135 ordinary weak-treble variants and the 54 filtered weak-treble variants. In each band allow no additional losses of 1 percentage point or more. Require the mean over the usual 300 damaged cases to stay within 0.03 pp below Film or improve. Across the 120 extra filters allow 0.10 pp below Film and require the worst case to hold or improve.

| Change in magnitude error vs decoded input | Current Film | Plain weighted |
| --- | ---: | ---: |
| 12–20 kHz mean, ordinary | +4.536 pp | +4.554 pp |
| 8–20 kHz mean, ordinary | +2.324 pp | +2.300 pp |
| 12–20 kHz mean, extra filters | +5.070 pp | +8.279 pp |
| 8–20 kHz mean, extra filters | +3.840 pp | +4.960 pp |
| Worst change at 12–20 kHz, extra filters | −46.359 pp | −1.228 pp |
| Losses of at least 1 pp at 12–20 / 8–20 kHz, extra filters | 8 / 3 | 1 / 0 |
| Largest edit on an original, relative RMS | −43.33 dB | −41.88 dB |

A positive number means lower error. The plain weighted model illustrates the trade-off. Its biggest change to an original grew by 1.45 dB, on a recording with very little energy above 12 kHz. All 12 candidates exceeded the original-control allowance. None advanced to external scoring. See the [complete screen](../../docs/results/adaptive/crossfit-screen.csv). This study changes both the training corrections and the set of low-pass inputs, so their individual contributions remain unknown.

## Reproduce

Use a full checkout, the [training prerequisites](../README.md) and private temporary storage. The following Bash commands reproduce the plain weighted example. Use new work and output directories when changing the recipe. Keep checkpoints and audio outside the checkout. As with the other studies, different builds, codecs or backends can change the numbers.

```bash
set -eo pipefail
root=$PWD
study="$root/training/studies"
manifest="$root/model/adaptive/sources.txt"
box=$(mktemp -d /var/tmp/air-crossfit.XXXXXXXX)
mkdir -p "$box"/{first,second,heads,edits}
git archive 3d65a58 | tar -xf - -C "$box/first"
git archive 4818346 | tar -xf - -C "$box/second"
export RAYON_NUM_THREADS=7
cd "$box/first/training"
cargo build --locked --release --features gpu --bin fit --bin prepare --bin extract
first="$PWD/target/release"
"$first/prepare" "$manifest" "$box/data" --download
"$first/extract" "$manifest" "$box/data"
for f in {0..4}
do
    p="$box/heads/$f"
    awk -v f="$f" '$1=="dev"{print;next} $1=="train"{if(n%5!=f)print;n++}' "$manifest" >"$p.txt"
    awk -v f="$f" '$1=="train"{if(n%5==f)print;n++}' "$manifest" >"$p-hold.txt"
    "$first/fit" "$p.txt" "$box/data" "$p" --auto --dropout
    "$first/fit" "$p.txt" "$box/data" "$p" --auto --dropout --resume
done
cmp <(sort "$box"/heads/*-hold.txt) <(grep '^train ' "$manifest" | sort)
cd "$box/second"
for name in calibration context crossfit
do
    git apply "$study/$name.patch"
done
cd training
cargo test --locked --release --features gpu --bin calibrate --bin correction
cargo build --locked --release --features gpu --bin fit --bin correction --bin calibrate
bin="$PWD/target/release"
for f in {0..4}
do
    p="$box/heads/$f"
    "$bin/correction" "$p-hold.txt" "$box/data" "$box/edits" train "$p.txt" "$p/best.f32le"
done
"$bin/correction" "$manifest" "$box/data" "$box/edits" dev
mkdir "$box/plain"
ln -s "$box/data/pairs" "$box/plain/pairs"
for split in dev train
do
    "$bin/calibrate" "$manifest" "$box/plain" "$box/edits" "$split" learn
done
"$bin/fit" "$manifest" "$box/plain" "$box/fit" --auto --dropout --weighted
for checkpoint in "$study/context.f32le" "$box/fit/best.f32le"
do
    "$bin/calibrate" "$manifest" "$box/plain" "$box/edits" dev "$checkpoint" 1.5 1 --bounded > "$box/$(basename "$checkpoint").csv"
done
```

Add the feature `risk` or `asymmetric` to all second-stage commands for the other teachers. Use `wide` for the wider fit, `--dropout --balanced` for balanced and just `--auto` for regular. The patched paths include the two teacher flags. Keep a separate data directory symlinking only the input pairs for each teacher. Each rendered CSV has 638 rows plus a header. The [patch](crossfit.patch) has no effect on an ordinary build.
