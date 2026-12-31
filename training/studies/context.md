# Do neighboring frames help a second stage?

This study tests whether a second network can reduce mistakes in [Air 2](../../docs/adaptive.md) by consulting the next few frames. The optional Film trial uses both networks. The regular model keeps its 5 ms delay. Use the pinned checkout below only to reproduce the study. The second stage needs its own features and labels. Never substitute these weights for the first stage.

## Method

Keep the first-stage 5 ms result and save just its difference from the time-aligned input. The second stage uses 2,048-sample Hann windows at 48 kHz and a 512-sample hop. Both channels share the same gain per band. The [original two-stage study](calibration.md) analyzed one window at a time. This study makes three changes.

1. The estimator sees changes in the input spectrum and the level of the existing addition up to four hops ahead. Weights decrease from four to one. If there is no active correction in a future frame, use the current input spectrum and the power floor for the missing addition. No clean reference features enter the network.
2. A teacher with the clean reference scores gain factors between zero and two in steps of 0.25. Pool each gain's change in squared spectral magnitude error across nine frames, with triangular weights from one to five and back. Use the minimum-cost factor per 1 kHz band from 8 to 20 kHz. A second target estimates the benefit of scaling the correction by 1.5, relative to leaving the input alone.
3. Use the frozen first-stage output to test both the standard and [extended, varied training recipes](../README.md). The loss multiplier for `--weighted` in this study is `1 + 0.75 × helpfulness × (target_gain − 1)`. The network estimates 12 gains and 12 confidence values. A cap, confidence penalty and the existing `--bounded` energy checks affect the addition only.

The [streaming renderer](../../src/film.rs) buffers 240 + 2,048 + 4 × 512 = 4,336 frames, or **about 90.33 ms** at 48 kHz. The dry path keeps this delay even while the prediction is held. A route change clears pending edits, history and activity immediately. A separate delay line preserves every queued original sample. Lip sync depends on the player and the rest of the path.

## Model selection on development audio

The 202 training recordings produce 1,873,256 usable windows with the 20 s recipe and 5,322,435 with the 60 s recipe. Both use the same 258,058 development windows from 29 separate recordings. The balanced sampler limits each training recording to eight batches. For each recipe we trained four 295,384-parameter networks for 16 epochs using plain training, dropout, dropout with balanced sampling, and dropout with weighted loss. Each automatic CPU/Vulkan probe selected Vulkan. Each restored checkpoint matched its saved weights byte for byte. See [eight runs](../../docs/results/adaptive/context-fits.csv) and [128 epoch records](../../docs/results/adaptive/context-epochs.csv).

The [48 development comparisons](../../docs/results/adaptive/context-screen.csv) combine each fitted model with caps 1.5, 1.75 and 2, and confidence penalties 1 and 1.25. Use only the bounded render. The [evaluation](../../docs/adaptive.md#held-out-recordings) gives 20 qualifying references × 15 damaged variants. Values below are reductions in normalized spectral magnitude error against the clean recording, in percentage points (pp).

| System | 12–20 kHz mean | 8–20 kHz mean | Worst changes, 12 / 8 | Largest clean / weak-treble edits |
| --- | ---: | ---: | ---: | ---: |
| [Live Air 2](../../docs/results/adaptive/revised-dev.csv) | 4.426 | 2.271 | −0.922 / −0.121 | −42.94 / −38.16 dB |
| [Selected centered model](../../docs/results/adaptive/context-dev.csv) | 4.536 | 2.324 | −0.681 / −0.089 | −43.33 / −37.22 dB |

Require higher means in both bands, no losses of 1 pp or more, no new sample overs and no extra clean edits above −60 dB. Limit the increases in largest clean and weak-treble edits to 1 and 2 dB. Of 48 settings, 27 cleared these requirements. To prioritize smaller unintended edits we further preferred no increase in the largest clean edit and at most a 1 dB increase on weak-treble variants. Four settings met that preference. Among those, the highest sum of mean gains used the short weighted recipe at epoch 15, cap 1.5 and confidence penalty 1. Development improvements were small, +0.110 and +0.052 pp. Both paired bootstrap intervals included zero. This screen involved model selection.

## Frozen decision

Test only that candidate against the unmodified live Air 2 on [40 new recordings](../../model/adaptive/context.txt). See [provenance and separation](../../model/adaptive/README.md#centered-context-study). The previous 38, 44 and 87 recordings have no role in selecting these weights or in this decision.

| File | SHA-256 |
| --- | --- |
| Decision manifest | `b115bb2b2175dfd3fa346e4dea0243d63784d460cb8f1e4704a9b85bb9427873` |
| [Second stage](context.f32le), 1,181,536 bytes, MIT | `3da9c998f738303cbc2ce35b50ecd53106fe216cb6259b0f7998dd22aef0e88f` |
| Live first stage | `4dce073bd925cda962f867a2928fbbbb051dec3bf6a90cbe1aa49cc00d1e85d3` |

Require both paired 95% recording-bootstrap lower bounds to exceed zero, no extra losses of at least 1 pp in either band, no additional sample overs and no extra unencoded edits above −60 dB. Reject any increase above 1 pp in either worst loss, above 1 dB in the largest clean edit or above 2 dB in the largest weak-treble edit. A pass would justify a listening trial. It cannot establish human preference. Never use this panel for additional candidate selection.

## Outcome on the 40 new recordings

The [decision and candidate](https://github.com/rexllz/hifi-curve/tree/04d147d) were fixed before scoring. Of 40 references, 37 passed the −55 dB energy threshold. Each contributed 15 degraded cases, giving 555 comparisons. [Live](../../docs/results/adaptive/live-context.csv) and [centered](../../docs/results/adaptive/centered-context.csv) files both keep 640 rows including the original controls and three weak-treble recordings.

| Band | Mean reduction vs input, live → centered | Paired difference with 95% recording interval | Better / small / worse vs input, live → centered | Worst changes vs input |
| --- | ---: | ---: | --- | ---: |
| 12–20 kHz | 2.287 → 2.716 pp | +0.429 [+0.132, +0.823] pp | 263 / 271 / 21 → 277 / 263 / 15 | −93.99 → −82.66 pp |
| 8–20 kHz | 1.933 → 2.081 pp | +0.148 [+0.060, +0.254] pp | 231 / 313 / 11 → 243 / 305 / 7 | −10.73 → −9.44 pp |

**Proceed to a listening trial.** Both bands improved on 26 of the 37 recording averages. The paired gain stayed positive when leaving out any single recording, ranging from +0.290 to +0.456 pp at 12–20 kHz and +0.111 to +0.158 pp at 8–20 kHz. Restricting the comparison to 444 encoded and transcoded examples gave +0.372 and +0.116 pp. Neither stage introduced sample overs. Both left 36/40 unencoded recordings at the numerical floor and changed one above −60 dB. The largest clean edit fell from −36.86 to −37.70 dB. The largest weak-treble edit fell from −86.25 to −86.72 dB.

The middle paired change between models was **0.00 pp** in both bands. Comparing centered directly with live at 12–20 kHz, 47 cases improved by at least 1 pp and 13 worsened by at least 1 pp. The largest additional loss was 3.39 pp on 579079 at MP3 48 kb/s. On 263774, even clean playback triggered a large edit. Its artificial 16 kHz low-pass case caused the worst loss against the input for both versions. These limitations matter to anyone choosing between the two models. An improvement in the mean does not guarantee an audible benefit or justify adding delay to every application.

A separate build regenerated the PCM, all 231 training and development feature files, the selected weights and the development results. The features, checkpoint and full development CSV matched byte for byte on the same host. This confirmation repeats a fit, so the eight-run search count excludes it.

## Reproduce

Use a full Git checkout with commit `4818346`, the [training prerequisites](../README.md) and a private scratch directory on disk. The commands below reproduce the short weighted model. Use separate directories for different recipes. Allow at least 75 GiB for the short recipe, more than 200 GiB for the long recipe. Omit the GPU feature to use CPU training. Different toolchains, codec versions and numerical backends can change results.

```sh
root=$PWD
study="$root/training/studies"
box=$(mktemp -d /var/tmp/air-context.XXXXXXXX)
mkdir "$box/tree"
git archive 4818346 | tar -xf - -C "$box/tree"
cd "$box/tree"
git apply "$study/calibration.patch"
git apply "$study/context.patch"
export CARGO_TARGET_DIR="$box/build"
cd training
cargo test --locked --release --features gpu
cargo build --locked --release --features gpu --bins
bin="$CARGO_TARGET_DIR/release"
manifest="$root/model/adaptive/sources.txt"
"$bin/prepare" "$manifest" "$box/data" --download
for split in dev train
do
    "$bin/correction" "$manifest" "$box/data" "$box/delta" "$split"
    "$bin/calibrate" "$manifest" "$box/data" "$box/delta" "$split" learn
done
"$bin/fit" "$manifest" "$box/data" "$box/fit" --auto --dropout --weighted
"$bin/calibrate" "$manifest" "$box/data" "$box/delta" dev "$box/fit/best.f32le" 1.5 1 --bounded > "$box/dev.csv"
"$bin/summarize" "$manifest" dev "$root/docs/results/adaptive/revised-dev.csv" "$box/dev.csv"
```

For the long recipe add `--extended --varied` to `prepare`. To evaluate the published checkpoint directly, stop after building the binaries in the patched tree and use the following commands. The second-stage CSV reports zero for the unavailable cutoff. Its activity counter measures windows with positive gain. Compare the aligned signals and edit statistics.

```sh
panel="$root/model/adaptive/context.txt"
"$bin/prepare" "$panel" "$box/new" --download
"$bin/correction" "$panel" "$box/new" "$box/edits" audit
"$bin/evaluate" "$panel" "$box/new" audit bundled > "$box/first.csv"
"$bin/calibrate" "$panel" "$box/new" "$box/edits" audit "$study/context.f32le" 1.5 1 --bounded > "$box/second.csv"
"$bin/summarize" "$panel" audit "$box/first.csv" "$box/second.csv"
```

## Check the streaming implementation

The frozen reference ran on whole files. For verification a separate build also drove the streaming renderer one frame at a time, draining its delay and zero-padding the second stage at the known end. The two implementations produced equal floating-point stereo samples for all 585,495,503 aligned frames across 640 inputs on the test host. This check precedes EQ and the shared sample-overflow guard. The desktop treats audio as a continuous signal, so it does not know a file's end in advance.

After the commands above, use the unpatched current checkout for the following independent check. Fields 7 and 8 differ by design. The streaming meter tracks the delayed edge estimate and complete output hops with a surviving edit. The offline study counts candidate windows. The command compares all other columns in Bash. Toolchain or platform differences can affect the last decimal places.

```sh
cd "$root/training"
CARGO_TARGET_DIR="$box/live" cargo build --locked --release --bin evaluate
"$box/live/release/evaluate" "$panel" "$box/new" audit film > "$box/stream.csv"
cmp <(cut -d, -f1-6,9- "$box/stream.csv") <(cut -d, -f1-6,9- "$box/second.csv")
```
