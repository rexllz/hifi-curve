# Detecting damage separately from estimating a correction

The [transient study](transient.md) protected narrow tones and attacks, but none of its settings met the development criteria. A network that predicts how to change a band may see too little of the surrounding spectrum to establish that a change is justified. Here a second network makes one decision for the entire analysis window. This is an offline study for signals with substantial upper treble, including high-rate lossy audio.

## Method

Freeze the [band shaper](shaper.f32le) from the short, plain Guarded fit and keep its input and output representations. This lets the detector veto an edit without changing the underlying prediction. Require post-16 kHz power of at least −60 dB relative to total power and at least 1% of the power between 8 and 16 kHz. Keep the original protection for attacks and tones, and smooth both scores by 0.12 per hop. Use 2,048 samples per window with a 512-frame hop at 48 kHz.

The detector uses 256 inputs. Take 120 measurements of spectral power, flatness, peaks, attacks, slope and upper edge, plus 80 of stereo coherence, common magnitude, channel imbalance and 20–24 kHz energy. Use 40 more to describe variation and edge energy across offsets of −6, −3, −1, 1 and 3 hops. At −6, −1, 1 and 3 hops, append three upper-band powers and the transient support score. Left and right channel swaps leave these features unchanged.

- **Coded** learns 1 on encoded windows and 0 on originals.
- **Change** estimates the mean of the two strongest changes in normalized magnitude across usable bands. In each band map a distance of 0.05 to zero and 0.23 to one with a linear ramp, clamped at both ends. Use zero on originals.

Each target is repeated across 12 confidence outputs, plus 12 centered regression targets with 0.5 subtracted. Use the mean of the 12 predicted probabilities for rendering. Train on the [earlier recipes](fullband.md#development-results) with originals repeated four times. Keep the same pool of 202 training and 29 development recordings. The short recipe yields 1,374,044 training rows and the varied one 3,076,481. Use the same 135,093 development rows in each. All [16 fits](../../docs/results/adaptive/detector-fits.csv) selected Vulkan after a CPU comparison. Each had a distinct checkpoint and passed the restore test. See [all 256 epochs](../../docs/results/adaptive/detector-epochs.csv).

## Selection

The [128 settings](../../docs/results/adaptive/detector-screen.csv) include a repeated local-only baseline per fit. That baseline uses the existing attack and band tests. Light, medium, firm and strict additionally require a detector score of 0.35, 0.55, 0.75 or 0.90. Fade to full support over the next 0.10. The last three each get an additional trial with the shaper scale raised from 1.35 to 1.65 before the gain bounds and power normalization.

Require both Opus rates at 48 and 96 kb/s to improve by at least 0.25 percentage points (pp) on average in **each** of 12–20 and 8–20 kHz against decoded input. Allow no losses of 1 pp or more among 300 qualifying damaged inputs and no new sample overs. Require clean and weak-reference edits at or below −65 dB relative RMS. Prefer −70 dB on both. Then maximize the smallest of the four means to six decimal places and resolve ties by target, recipe and gate name.

Eight settings passed. All used Coded and Light. The small differences do not establish superiority of one fit over the others. Select only the [varied weighted checkpoint](detector.f32le) at epoch 12. Its largest clean and weak edits were −71.09 and −82.83 dB. The means at 12–20 kHz were +0.739 and +0.475 pp. At 8–20 kHz they were +0.529 and +0.253 pp. The average across all 15 conditions was +0.084 and +0.054 pp. All local-only baselines failed on control levels.

## External decision

The three [earlier panels](distribution.md#external-check) are regression tests. Check the fixed detector and shaper together against the decoded input, without EQ, Air 2 or Film. For each of 264 earlier recordings as a group, 37 treble clips as a group and 69 instrument recordings as a group, require positive means at both Opus rates and in both bands. Require zero losses of 1 pp or more in either band on qualifying damaged examples, zero new sample overs, and no edits above −60 dB on original or weak-treble controls. A passing result would require additional recordings, a comparison to the current Film path, a streaming cost and parity check, and listening tests.

## Outcome

**Keep this model offline.** Selection was frozen in `dfe9ace`. The complete development render reproduced all 3,712 rows exactly. Each Opus column lists the mean reduction in error at 12–20 / 8–20 kHz in pp. Counts compare the 12–20 kHz result with decoded input for every eligible damaged variant, using 1 pp in either direction as the reporting threshold.

| Panel | Opus 48 | Opus 96 | Better / small / worse |
| --- | ---: | ---: | ---: |
| [Earlier 196/264](../../docs/results/adaptive/detector-recheck.csv) | +0.906 / +0.571 | +0.542 / +0.233 | 123 / 2,817 / 0 |
| [Treble 32/37](../../docs/results/adaptive/detector-treble.csv) | +0.859 / +0.536 | +0.528 / +0.222 | 19 / 461 / 0 |
| [Instruments 60/69](../../docs/results/adaptive/detector-instruments.csv) | +1.499 / +1.141 | +1.043 / +0.671 | 67 / 831 / 2 |

The 12–20 kHz means over all 15 variants were +0.099, +0.094 and +0.173 pp. Each median was zero. The test retained 3, 0 and 13 time-alignment warnings, respectively. There were no new sample overs. Weak-reference edits never exceeded −72.41 dB. Of 370 unencoded clips, 359 stayed at the numerical floor. One exceeded the −60 dB ceiling at −59.45 dB.

The prior projection failures on glass and balloon sounds no longer crossed the 1 pp threshold. A Thai gong and a tambourine finger roll lost 1.19 and 1.45 pp at 12–20 kHz with Opus 96. Neither had an estimated timing offset. The change relative to the input was −74.17 dB on the gong and −22.92 dB on the tambourine. Similar spectral scores can describe very different edit strengths. There were no losses of 1 pp or more at 8–20 kHz.

## Reproduce

Follow the [transient build](transient.md#reproduce) on `116457c`. Apply [detector.patch](detector.patch) after all four earlier patches. Its SHA-256 is `b375804ac09f2e9333715d038eebf000f642137bce2bbd938d9f6062f9ef7584`. Use `gpu,guarded,projection` for Coded, adding `change` for Change and `wide` for the wider fitter only. Use the original short and varied preparation commands, independent work directories and the [same training flags](fullband.md#reproduce). The selected detector uses `--auto --dropout --weighted`. Restoring with `--resume` should preserve the checkpoint. To evaluate the MIT-licensed frozen pair, keep the manifest and directory layout of the [projection audit](distribution.md#reproduce) and replace the rendering step.

```sh
"$bin/shape" "$panel" "$box/$name" audit "$study/shaper.f32le" "$study/detector.f32le" --all |
    awk -F, 'NR == 1 || $7 == "light"' > "$box/$name.csv"
"$current/summarize" "$panel" audit --cases "$box/$name.csv"
```

For development use the training manifest and matching preparation directory, replace `audit` with `dev` and keep all gates for the screen. The SHA-256 of the shaper is `6192f87dfdc4a0ac613fba7cc12b1189594492d74a3b1babb2acd05f8f2cd75a`. For the detector it is `12908fee83d78db947a6b4d9b3a8ad177836f5396e3bc7838e8da1a07ff1e1b1`. Together they contain 590,768 parameters.
