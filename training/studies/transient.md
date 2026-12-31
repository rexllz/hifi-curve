# Can protecting sharp attacks prevent mistakes?

The earlier [projection study](distribution.md) sometimes penalized a single pop or shatter. This study stays offline. It asks if short-time features can make the same type of correction safer, using development audio alone for selection.

## Method

Split each analysis window into eight 256-frame intervals. Calculate second-difference energy and crest across the two channels. Give zero support when one interval contains half the energy or more, or a peak is at least 96 times the mean power. Taper support before these limits. Keep the same 2,048 samples per window, 512-frame hop and three future hops.

- **Frozen** tests the previous projection checkpoint without refitting.
- **Transient** replaces 20 of its feature values with time-domain energy, contrast and peak measurements. The first recipe gives 1,605,447 training and 171,194 development rows. The varied recipe gives 3,472,524 training rows.
- **Guarded** adds one more unencoded condition per training and development frame where usable, bringing the sampling count from three to four. Scale the predicted-change and confidence targets by the square root of attack support. This gives 1,805,919 or 3,858,999 training and 192,680 development rows.

The render uses 60% of the strongest band score and 40% of the next strongest, multiplied by attack support and smoothed. Compare open, soft, strong and strict thresholds of 0, 0.10, 0.17 and 0.25. The open variant still requires diffuse energy and attack support. The predicted change is 15% stronger before the existing gain bounds. Normalization preserves power in each band before overlap-add.

Use the same 202 training and 29 development recordings throughout. Each pair of input target and duration uses three standard-width fits (plain, dropout, dropout with weighting) and one wider fit with dropout and weighting. All [16 runs](../../docs/results/adaptive/transient-fits.csv) selected Vulkan after a CPU probe, produced distinct weights and passed a checkpoint restore. See the [256 epochs](../../docs/results/adaptive/transient-epochs.csv).

## Decision

Require a mean reduction of at least 0.25 percentage points on each Opus rate (48 and 96 kb/s) at both 8–20 and 12–20 kHz. Allow no new sample overs, no losses of 1 pp or more on the 300 qualified cases and no edits above −65 dB on clean or weak-treble controls. Prefer a −70 dB ceiling and maximize the smallest of the four mean reductions within that group.

**None of the [68 settings](../../docs/results/adaptive/transient-screen.csv) passed.** All avoided new sample overs and losses of 1 pp or more. The ten settings meeting both control ceilings missed the improvement requirement. The other 58 edited at least one control too much.

| Example | Smallest reduction across four means | Largest clean edit | Largest weak edit |
| --- | ---: | ---: | ---: |
| Transient, varied plain, open | +0.294 pp | −56.51 dB | −82.13 dB |
| Frozen, soft | +0.244 pp | −66.25 dB | −85.63 dB |
| Guarded, short plain, strong | +0.244 pp | −65.93 dB | −83.38 dB |

No model proceeds to external scoring here. The development panel does not establish whether the two earlier failures would be fixed.

## Reproduce

Follow the [projection commands](distribution.md#reproduce) at `116457c` and apply [transient.patch](transient.patch) last. Its SHA-256 is `718c470d3d1df9182282e462ebe30e15309a204a1cbc2c28001553d7e32b074e`. Build with `gpu,projection,transient` or `gpu,projection,guarded`, adding `wide` for wide fitting. Use separate feature directories. Evaluate the resulting best weights on `dev` with `shape … --all`. For the frozen comparison build with `gpu,projection` and use [distribution.f32le](distribution.f32le). No desktop component loads these files.
