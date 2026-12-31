# How much can training discourage changes to originals?

A filtered copy can be indistinguishable from a recording with limited treble of its own. The earlier [cross-fitting study](crossfit.md) improved the response to synthetic low-pass inputs but every candidate made a larger edit on at least one unencoded control. Can a more cautious teacher resolve this?

## Training

Reuse the same five first stages, out-of-fold corrections, features, gain limits and 202/29 recording split. Modify only the training targets or their frequency. The development labels are identical to the plain cross-fit teacher. Comparing hashes of all 29 development files verified this property for each target.

| Target | Change relative to plain cross-fitting | Training windows before per-recording subsampling |
| --- | --- | ---: |
| Faint | Fade the gain and confidence targets for each 1 kHz band from zero at −75 dB to full at −55 dB of reference band power relative to the input. | 2,868,426 |
| Small | Downweight targets if even the best grid gain would save less than about 1% of the reference band power in squared error. Apply the square root of this fraction, capped at one, with a small floor in the denominator. | 2,868,426 |
| Original | Repeat original windows 32 times in place of eight, with target gain and confidence zero. | 3,140,490 |

The teacher can use the uncompressed reference. The deployed features cannot. Train the same four recipes for each target. Each of the [12 fits](../../docs/results/adaptive/protected-fits.csv) used Vulkan and restored the best checkpoint after 16 epochs. See [epoch metrics](../../docs/results/adaptive/protected-epochs.csv).

## Decision

**No replacement.** The [development screen](../../docs/results/adaptive/protected-screen.csv) retained the criteria of the [previous comparison](crossfit.md#development-decision). The worst unencoded edit ranged from −42.10 to −41.64 dB relative to input. The current Film checkpoint measured −43.33 dB. Every candidate exceeded the 0.5 dB allowance despite the new penalties. The test saw no new sample overs or losses of 1 percentage point or more on the usual 300 damaged cases. Neither observation establishes listening quality.

The balanced Original recipe retained the best minimum change across the four means. Against the current Film comparison, its ordinary 12–20 kHz error reduction changed from 4.536 to 4.572 pp and 8–20 kHz changed from 2.324 to 2.318 pp. The additional 120 synthetic cases improved from 5.070 to 8.217 pp and from 3.840 to 4.935 pp, respectively. These are development results. No single checkpoint advanced to the external panel.

## Reproduce

Follow [cross-fitting](crossfit.md#reproduce), applying [protected.patch](protected.patch) immediately after `crossfit.patch`. Keep the five folds and the correction cache. For the second stage select exactly one of `gpu,faint`, `gpu,small` and `gpu,original` as the Cargo features for the build, including both `fit` and `calibrate`. Use a separate output and feature directory for each. The balanced Original run uses `--auto --dropout --balanced`. A restored run with `--resume` should return the same checkpoint. The rendering command is unchanged.
