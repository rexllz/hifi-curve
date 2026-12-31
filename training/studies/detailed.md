# Does a more detailed spectrum help Film?

This is a research comparison against [Film](context.md). The desktop renderer stays unchanged. Fine structure near a cutoff could help the second model distinguish an intentional roll-off from a codec artifact. A clean source and its low-pass version can still sound different while sharing the same sample rate.

## Experiment

Keep the live first stage, 2,048-sample second window, four future hops, 12 second-stage gains, gain cap 1.5, confidence penalty 1 and bounded rendering. Replace 60 coarse history, stereo and difference features with input power at 200 Hz spacing from 8 to 20 kHz. As before, the remaining 40 time-difference slots hold forward context. Give rare edits on unencoded examples a zero-gain, zero-confidence target. Repeat those rows eight times for training only.

The **edge** target retains the original confidence labels on degraded examples. The **cautious** version scales them by the square root of the error saved at the first-stage gain divided by added power, clipped to the unit interval before taking the square root. This teacher has access to clean references only when it makes the training labels.

Each target uses the same 202 training and 29 development recordings as [the context study](context.md). There are 1,878,478 short or 5,337,408 varied training windows before balanced sampling, and 258,058 development windows. For each data length, fit four 295,384-parameter networks (plain, dropout, dropout with balancing, dropout with weighting) and two 669,208-parameter networks (both dropout variants with balancing or weighting). Each of the [24 fits](../../docs/results/adaptive/detailed-fits.csv) selected Vulkan after a CPU comparison. All [384 epochs](../../docs/results/adaptive/detailed-epochs.csv) are present. Two long runs continued from saved state after interruption. Each restored best checkpoint matched its saved file.

## Freeze the decision

On development data require mean error reduction over decoded audio of at least 4.48629 percentage points in 12–20 kHz and 2.27385 in 8–20 kHz. These allow at most 0.05 pp below Film and require both to beat regular Air 2. Allow no losses of 1 pp or more or new sample overs. Keep the largest edit on unencoded and weak-treble controls at or below −43.3342 and −37.2178 dB, respectively. These are Film's development values.

Of [24 settings](../../docs/results/adaptive/detailed-screen.csv), 15 qualified. Minimize the larger of the two maximum control edits. This selects **edge, short weighted, epoch 10**. Mean reductions were 4.52976 and 2.31816 pp. The largest edits on the two groups were −45.429 and −37.5287 dB. These are selection results.

* [Weights](detailed.f32le) under MIT, SHA-256 `dd8342eaa11130e5afcb6c2a3fce22f8e21c588704507bb1ba073b05647b0d8c`
* [Patch](detailed.patch) under MIT, SHA-256 `de81f0c73f11b378124f9c0371775cab17659c4210e2347363015e5f3072fc98`

Only compare this checkpoint on the [264 earlier recordings, 37 bright recordings and 69 instruments](distribution.md#reproduce). On each of the first two panels require improvement over Film in both bands with positive lower 95% paired recording-bootstrap bounds, no larger control maxima, no extra controls above −60 dB, and no worse loss counts or worst losses. Require no new sample overs or extra losses of at least 1 pp on any panel. An external failure ends the experiment. Reusing earlier material is a regression check. It cannot prove performance on new recordings.

## External comparison

**Keep the existing Film model.** The [frozen decision](https://github.com/rexllz/hifi-curve/tree/74480db) preceded these checks. Replaying the frozen checkpoint reproduced all 464 development rows. Here each recording with reference treble at or above −55 dB contributes 15 cases. Each interval resamples eligible recordings 10,000 times. A positive difference means less error than the current Film implementation.

| Recordings used / total | Band | Difference in pp, 95% interval | Losses ≥1 pp vs input, Film → candidate | Worst change vs input, pp |
| --- | --- | --- | --- | --- |
| 196 / 264 earlier | 12–20 kHz | +0.028 [−0.017, +0.079] | 84 → 81 | −174.72 → −182.74 |
| | 8–20 kHz | −0.003 [−0.016, +0.011] | 45 → 43 | −9.44 → −9.04 |
| 32 / 37 bright | 12–20 kHz | −0.017 [−0.074, +0.039] | 12 → 15 | −7.89 → −8.54 |
| | 8–20 kHz | −0.020 [−0.039, −0.005] | 3 → 0 | −1.50 → −0.85 |
| 60 / 69 instruments | 12–20 kHz | −0.002 [−0.037, +0.032] | 3 → 4 | −10.48 → −11.55 |
| | 8–20 kHz | −0.002 [−0.019, +0.016] | 0 → 1 | −0.03 → −2.07 |

With the same inputs and alignment checks there were no new sample overs. Of 370 unencoded controls, the number with edits above −60 dB stayed at nine. Maximum edit on the 264 earlier controls fell from −37.70 to −37.90 dB. On the 37 bright controls it rose from −44.36 to −43.98 dB. The extra spectral detail and control weighting did not consistently reduce false positives. The distribution of harm matters here even when the mean barely changes.

## Reproduce

Start with [Film reproduction](context.md#reproduce) at `4818346`. Apply `git apply "$study/detailed.patch"` immediately after `context.patch`. Use new feature directories. The short weighted example now gives the edge recipe. Add the Cargo feature `cautious` for that target, or `wide` to train a larger network. Use the regular build to score the published checkpoint. In the panel commands use `"$study/detailed.f32le"` and the three manifests from [the previous comparison](distribution.md#reproduce). Use the current unpatched `evaluate … audit film` for the baseline and `summarize` for paired comparisons. Generated weights from different builds may differ.
