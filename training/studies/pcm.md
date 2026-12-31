# Does the player's original sample rate help Air?

A player can hand the server 16 kHz stereo PCM or first convert the same samples to 48 kHz. In both cases the graph may operate at 48 kHz. The lower declared rate supplies one more piece of evidence. A narrowband **output** such as headset call mode is a different problem and remains excluded.

## Isolate the metadata

The main [evaluation](../../docs/adaptive.md#final-87-recording-check) deliberately presents every decoded version as 48 kHz. Here we keep the original 48 kHz graph samples identical and set only the reported input rate to 16, 22.05 or 32 kHz for `lp8`, `lp11` and `lp16`. These recordings really went through those intermediate rates in preparation. We do not simulate a particular device or PipeWire resampler. All other cases retain the 48 kHz hint.

The shipping renderer already relaxes its confidence requirement near a known Nyquist limit. On the 29 development recordings, 20 pass the −55 dB reference screen. Compared with hiding the rate, telling the renderer the actual rate reduces mean error by 0.034 / 0.021 percentage points at 12–20 / 8–20 kHz in regular Air 2 and 0.053 / 0.026 in Film. Only the three intended conditions change. We compare all candidates against **that existing rate-aware behavior**.

## Two changes to test

1. The normal gate fades synthesis between 15 and 16 kHz. Restore a fraction of the tapered evidence when a single verified stream declares 15–32 kHz and the measured cutoff agrees with half that rate to within 1,600 Hz. The three fractions are zero, one half and one. The edge test, donor checks, energy cap and output limits still apply.
2. In those same circumstances, try replacing the ordinary first network with a specialist. The 256 inputs retain their shape. For this low-rate input, replace the ten instantaneous bins and ten history bins at 20–22 kHz with ten distances from the cutoff and ten samples of spectral history at evenly spaced fractions of the available bandwidth. Keep the same three 320-wide hidden layers, 295,384 parameters, outputs, training targets and synthesis. Film's second stage stays frozen.

The [12 fits](../../docs/results/adaptive/pcm-fits.csv) used the original 202 training recordings and 29 separate development recordings. The fixed preparation contains 425,558 training windows from the three conversions, up to 20 seconds per recording. The varied one has 1,391,905 from those three and two hash-selected rates per recording, up to 60 seconds. Both validate on 38,465 windows. Each tries plain, dropout, guarded labels, weighted loss, dropout with guarded labels and dropout with weighted loss. See the [192 epochs](../../docs/results/adaptive/pcm-epochs.csv). All used Vulkan. All completed runs restored the same checkpoints on resume.

## Development decision

Pair each eligible case with the existing hinted renderer. Require an additional mean reduction of at least 0.12 pp at 12–20 kHz and 0.03 pp at 8–20 kHz. No clock mean can decline by more than 0.05 pp. For each band permit no extra losses of at least 1 pp versus input, at most 1 pp increase in worst loss and at most 1.5 pp loss against prior processing on any case. Require no increase in new full-scale overs and no increase over 1 dB in the largest edit of a weak-treble variant. Keep the 27 weak-treble cases out of relative error averages.

Four of [39 settings](../../docs/results/adaptive/pcm-dev.csv) passed for both renderers. Ranking by equal-weighted mean improvement across the two bands and two renderers selects **fixed preparation with dropout, epoch 11, full taper relief**. Regular Air 2 gained 0.366 / 0.152 pp and Film gained 0.394 / 0.129. This is a development result. The [candidate](pcm-fixed.f32le) has SHA-256 `63f41b58d03d8967a78a9c777c1df68a40d6390ef11f6b50f3ee71a552a27074`. The simpler control keeps the existing network with full taper relief. It also passed, with gains concentrated at 32 kHz.

## Regression decision

Freeze both the specialist and this simpler control before checking the [264 earlier recordings, 37 additional recordings and 69 instruments](distribution.md#reproduce). None enters training or development. These panels have been studied before and so are regression checks. Check both modes on identical input PCM and confirm that the 13 other cases per recording are unchanged.

To advance either option, require paired recording-bootstrap 95% lower bounds above zero in both bands on the earlier group and no negative band mean on either other group. For every group and both renderers retain the same loss-count, worst-case, 1.5 pp paired-loss, weak-edit and overflow requirements as on development. Prefer the simpler control unless the specialist passes and improves on it. A passing result still needs an independent panel and tests with real server conversions before live use.

## Reproduce

Use the [training prerequisites](../README.md#prepare-a-private-work-directory) and a clean scratch path. The [research patch](pcm-specialist.patch) applies to `391cef8`. Its SHA-256 is `edcc325ea36c35d6b79c9992295a50961761cbe0e89328347ba1ebf3cbe4d3ec`. Run in Bash from a checkout containing this study. The patched tree is for evaluation only. Keep every training directory separate from the ordinary model.

```sh
set -euo pipefail
root=$PWD
study="$root/training/studies"
box=$(mktemp -d)
git worktree add --detach "$box/source" 391cef8
git -C "$box/source" apply "$study/pcm-specialist.patch"
cd "$box/source/training"
cargo build --release --locked --features gpu --bins
bin=$PWD/target/release
manifest=../model/adaptive/sources.txt
"$bin/prepare" "$manifest" "$box/fixed" --download
"$bin/prepare" "$manifest" "$box/varied" --extended --varied --download
for mode in bundled film; do
    "$bin/evaluate" "$manifest" "$box/fixed" dev "$mode" > "$box/$mode-base.csv"
    "$bin/evaluate" "$manifest" "$box/fixed" dev "$mode" --pcm-hints > "$box/$mode-hints.csv"
done
for recipe in fixed varied; do
    "$bin/extract" "$manifest" "$box/$recipe"
    for option in plain drop guard weighted drop-guard drop-weighted; do
        flags=()
        case "$option" in *drop*) flags+=(--dropout) ;; esac
        case "$option" in *guard*) flags+=(--guarded) ;; *weighted*) flags+=(--weighted) ;; esac
        run="$box/$recipe/$option"
        "$bin/fit" "$manifest" "$box/$recipe" "$run" --gpu "${flags[@]}"
        "$bin/fit" "$manifest" "$box/$recipe" "$run" --gpu --resume "${flags[@]}"
    done
done

mkdir "$box/screen"
for method in base {fixed,varied}/{plain,drop,guard,weighted,drop-guard,drop-weighted}; do
    weights="$box/$method/best.f32le"
    if [[ "$method" == base ]]; then weights=base; fi
    for relief in 0 0.5 1; do
        for mode in bundled film; do
            "$bin/evaluate" "$manifest" "$box/fixed" dev "$mode" --rate-study "$relief" "$weights" \
                > "$box/screen/${method//\//_}-$relief-$mode.csv"
        done
    done
done
for mode in bundled film; do
    "$bin/summarize" "$manifest" dev --rates "$box/screen/base-0-$mode.csv" "$box/screen/"*-"$mode.csv"
done
```

For regression use the three manifests above, change `dev` to `audit` and supply the prepared directory for the corresponding panel. Use `--rate-study 0 base` for the reference, `--rate-study 1 base` for the control and `--rate-study 1 "$study/pcm-fixed.f32le"` for the specialist. Appending `--full` renders all 16 conditions so the unaffected rows can be checked.
