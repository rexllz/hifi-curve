# Adaptive Air

Air 2 (Adaptive Air) is an experimental CPU effect for the normal stereo playback route on Linux. It estimates where treble drops away, checks the output bandwidth and adds a small synthetic signal where the model expects a deficit. It can react to a 10 kHz low-pass in a stream already decoded to 48 kHz. It cannot identify the original codec or bitrate, determine artistic intent, undo all compression artifacts or reproduce the missing waveform.

## Try a session

Build the engine, plugin and controls together from the repository root.

```sh
cargo build --locked --release --features neural --workspace --lib --bins
target/release/hifi-curve run auto
```

Start a stereo stream in a browser, game or player using normal PipeWire routing. In another terminal run `target/release/hifi-curve status --json`. The active output should have two return channels and incoming streams. Ctrl+C stops a foreground session. Stop an existing Hi-Fi Curve service before a foreground trial. Neither a local build nor a foreground trial configures login startup.

| Choice | What it does |
| --- | --- |
| `run auto` | Selects `eq-air --adaptive --high-rate`. EQ uses a local device match when available and a mild five-band curve otherwise. |
| `run air-only --adaptive` | Follows supported graph clocks without requesting a faster one. Leaves EQ off. |
| `run eq-air --adaptive` | Runs Adaptive before EQ without a high-rate request. |
| `run eq-air --film` | Uses the optional second model before EQ. All filtered applications gain 90–94 ms of total processing delay. |
| `run air-only` or `run eq-air` | Uses Classic Air. Add `--high-rate` for Classic across supported rates. |
| [Dashboard or Noctalia](controls.md) | Select **Auto setup** with Air off. With Air on, compare **Classic**, **Air 2** and **Film**. EQ and Air can each be disabled. |

To compare the effect itself, keep volume, EQ and graph rate fixed. Use **Play 10 kHz cut** after each change. Every press restarts the same local passage. Compare with **Play original** through the same route. An ABX test can reveal an audible difference. Test preference separately. Changing the filter profile may briefly interrupt playback.

## How the decision is made

1. The host follows active links, negotiated PCM formats and output changes. It checks each channel on the input and return links. Missing channel labels hold Air 2. A persistent left/right swap [withdraws the affected filter](design.md#routing). It supplies a lone input's PCM rate when known. A mixer upstream can hide the number of actual applications. No microphone or application names are needed.
2. The engine analyzes a 48 kHz copy with 5 ms windows every 2.5 ms. It tracks roughly 60 ms of previous spectral energy, looking for a sustained drop around 7–16 kHz. An edge near the Nyquist limit of a low-rate source is supporting evidence. An intact wide spectrum, silence or a weak donor can prevent synthesis.
3. The [network](../model/adaptive/README.md) estimates twelve clean band levels and twelve deficit scores over 8–20 kHz. It runs only when the signal and device permit a correction. A stereo-linked renderer shifts existing bins, softens narrow donor peaks, follows transients and limits the total power of the addition. Its roughly 4.2 ms attack and 15.4 ms release affect only the synthetic component. No extra future samples are required for the trailing estimates.
4. The original signal stays at the graph rate, delayed to match the added signal. When there is little sample headroom, the renderer reduces the contribution it adds. The separate final stereo overflow guard can still act on above-full-scale audio, including EQ boosts. No fixed trim or full-band lookahead limiter is used by the independent effects.
5. The wired rate preference asks PipeWire for the highest advertised stereo candidate among 192, 176.4, 96 and 88.2 kHz. PipeWire can decline. Bluetooth keeps its negotiated transport. Processing an existing high-rate signal preserves the native dry path. A higher output clock alone cannot fill in missing musical information.

| Playback situation | Effect on synthesis |
| --- | --- |
| Wired stereo | Up to 20 kHz. A lower known device clock caps the highest complete band to 46% of its sample rate, rounded down to whole kHz. |
| Bluetooth stereo | Up to 18 kHz and 72% of the usual target gain. This is a conservative policy across codecs. |
| More than one active contributor | Air 2 waits. EQ remains available. Concurrent direct streams on the same output also suspend synthesis. |
| Uncertain route, unconfirmed input or output PCM format, mono input, communication, notification, production, DSP, virtual or linked streams, or test playback | Air 2 waits. Only the original delayed samples and any selected EQ continue. |
| Headset call profile, mono output, surround or excluded sink | No filter attached. Check the transport before diagnosing synthesis. |
| Unsupported Air clock | The current effects fall back to EQ only or direct DSP passthrough, as appropriate. |

### Reading the live status

The top-level `stream_rates_hz`, `filter_rate_hz`, `rate_hz` and `air_model_rate_hz` refer to the application formats, estimated processing clock, device PCM rate and analysis rate respectively. `adaptive` reports selection of Air 2 or Film. `classic_meter` identifies a route-aware Classic session. All three use the same checks for playback roles, a single stereo source and a complete signal path. Classic keeps its original gate and predictions, subject to the device ceiling. It reports a null `edge_hz`. Standalone Classic processing without the desktop controller has no graph to check. `air_status` is null while unavailable, including when the route is idle. During playback it includes the following fields.

| Field | Interpretation |
| --- | --- |
| `state` | `quiet`, `no-gap`, `uncertain`, `device-limit`, `route-unknown`, `mixed`, `communication`, `indirect` or `extending` on the latest analysis hop |
| `edge_hz` | Approximate spectral edge in 200 Hz steps when detected |
| `ceiling_hz` | Policy limit for added content on this output |
| `activity_percent` | Roughly 200 ms of smoothed activity. A value of 100 means synthesis ran on nearly every recent hop. It says nothing about added volume. |
| `addition_db` | Stereo RMS of the actual Air addition relative to the aligned original, before EQ. A null value covers an unavailable reading, a very quiet passage or negligible change. |
| `tracked_streams`, `mixed`, `source_hz` | Active contributors to the filter and the single-source format when available. Multiple sources leave the source rate null. |
| `wireless`, `device_hz` | Transport flag and negotiated output format observed by the worker |

The Linux adapter measures `10 log10(Σ(wet − dry)² / Σdry²)` across both channels after Air's output conversion, before EQ or the final overflow guard. It reads the existing dry delay, never subtracting signals at different timestamps. Ten 20 ms energy bins cover 200 ms. After a new route it skips the alignment delay and waits for a full window. Dry RMS below −90 dBFS or a difference below −120 dB relative to dry yields no number. The existing report word has room for the high 20 bits of a positive floating-point power ratio. Truncation costs under 0.003 dB. The status reader converts to decibels, rounded to tenths for JSON and whole dB for display.

`hifi-curve status --json` preserves the latest detector hop. `hifi-control status` describes recent playback. It can show `extending` through a short quiet or uncertain hop when a current verified route has both recent activity and a measured edit. It never carries a measurement across a hold, timing conflict, idle player or route revision. The two windows advance in different steps, so a boundary can differ by one update.

For context, the [87-recording check](#final-87-recording-check) also measured differences over *whole clips*. Among the 57 qualifying recordings, the median addition was 38.94 dB below input at MP3 64 kb/s and 45.22 dB below at AAC 96 kb/s. At AAC 160 and Opus 96 the median was at the numerical floor. Across all 855 damaged examples, 444 edits were at least 60 dB below input, including unchanged clips. To repeat, group [the rows](results/adaptive/revised-independent.csv) with `ref12_db >= -55` and `case != clean` by case and take the median of `delta_db`. These levels measure the size of an edit. Only a comparison with a reference can measure its error.

A route revision prevents a late reading from a previous player being attached to the next one. The controller also checks current links and the observed route before displaying a live result. They cannot identify headphones behind an analog amplifier or read the final acoustic response. A hardware display and the server's PCM rate may differ.

## Renderer selection

The revised renderer keeps the causal 295,384-coefficient network. It reduces the contribution on steady sounds, follows the rise of the donor band, adds a gentle downward tilt to the predicted targets and moves donor bins 60% toward a more uniform magnitude within each band. Both channels use the same factor. The per-frame power budget, sample headroom rules and 5 ms delay at 48 kHz are unchanged.

The [development render](results/adaptive/revised-dev.csv) improved mean 12–20 kHz error by 4.4259 pp against decoded audio. The [earlier renderer](results/adaptive/dev.csv) improved it by 4.1137 pp on the same 300 variants. The number of losses of at least 1 pp fell from seven to zero, with those seven losses concentrated on one recording. The 8–20 kHz mean moved from 2.19 to 2.27 pp. The largest clean edit was −42.94 dB. These are selection data.

We also trained 29 predictors including a 669,208-parameter network and models with 20 ms of future context. The best delayed predictor by mean 12–20 kHz gain reached 4.4335 pp with this renderer. It dropped to 2.2591 pp on 8–20 kHz versus 2.2715 pp for the causal model. This small, inconsistent difference does not justify extra latency even for movies. We are keeping that experiment in the offline trainer.

See the [training runs](results/adaptive/trials.csv), [epoch logs](results/adaptive/epochs.csv) and [replay guide](../training/README.md#compare-more-training-audio-and-a-longer-prediction-window). Each of the 29 fits used 16 epochs. All selected Vulkan on a measured batch comparison. Restoring each completed checkpoint reproduced its exported bytes. These are separate fits of correlated data, useful for model selection only.

The later [window study](../training/studies/README.md) added 55 fits. The two series together ran for 1,344 epochs in 84 training runs, including a reproducibility repeat. The 83 unique checkpoint hashes reflect variants of a small correlated source set.

## Held-out recordings

### Final 87-recording check

For ordinary playback we kept the 5 ms model after the [separate decision below](#does-the-65-ms-model-help). We then opened [87 new recordings](../model/adaptive/independent.txt). Each produces 16 rows including one clean control. **57 recordings** passed the −55 dB reference screen, giving **855** degraded examples. The 30 weak-treble references and their 450 variants remain available in the files. No parameters were selected on this panel.

A positive gain means lower spectral magnitude error against the reference. See the [measurement definition](#original-air-2-evaluation). The ±1 percentage point (pp) threshold groups tiny changes. It has no listening interpretation.

| Band and renderer | Median dry → wet error | Mean paired gain | Improved / small / worse | Worst change |
| --- | ---: | ---: | ---: | ---: |
| 12–20 kHz [Classic](results/adaptive/classic-independent.csv) | 69.25 → 68.87% | 0.08 pp | 14 / 841 / 0 | −0.03 pp |
| 12–20 kHz [first adaptive renderer](results/adaptive/original-independent.csv) | 69.25 → 66.40% | 3.54 pp | 381 / 448 / 26 | −11.93 pp |
| 12–20 kHz [Air 2 in this build](results/adaptive/revised-independent.csv) | 69.25 → 66.38% | 3.59 pp | 392 / 442 / 21 | −10.55 pp |
| 8–20 kHz Classic | 48.59 → 48.59% | 0.04 pp | 5 / 850 / 0 | −0.01 pp |
| 8–20 kHz first adaptive renderer | 48.59 → 47.13% | 1.96 pp | 327 / 514 / 14 | −6.55 pp |
| 8–20 kHz Air 2 in this build | 48.59 → 47.09% | 1.97 pp | 329 / 514 / 12 | −4.76 pp |

The median paired 12–20 kHz improvement was **0.42 pp**. The 57 per-recording averages improved on 56 recordings. Resampling whole recordings 10,000 times gave a 2.5th to 97.5th percentile interval of **+2.84 to +4.35 pp** for the mean improvement over the input. The improvement versus Classic was 3.50 pp with interval +2.78 to +4.25. The change versus the first adaptive renderer was just +0.049 pp with interval −0.072 to +0.175. The earlier [reserve](#independent-reserve-after-the-revision) went in the opposite direction. The renderer revision has no established overall advantage.

Removing the three artificial low-pass cases leaves **684 codec and transcode examples**. The 12–20 kHz mean reduction was **3.07 pp** (recording bootstrap +2.39 to +3.77), median paired gain 0.11 pp, counts 293 / 372 / 19. The corresponding 8–20 kHz figures were 1.58 pp, 0.06 pp and 234 / 439 / 11. The codec labels below describe controlled encodes of the same recordings. In playback Air 2 sees decoded samples.

| Example condition | Mean 12–20 kHz gain | Improved / small / worse |
| --- | ---: | ---: |
| MP3 at 64 kb/s | +9.48 pp | 48 / 9 / 0 |
| AAC at 96 kb/s | +3.53 pp | 40 / 13 / 4 |
| AAC at 160 kb/s | −0.25 pp | 0 / 55 / 2 |
| Opus at 96 kb/s | −0.04 pp | 0 / 56 / 1 |
| AAC 96 to Opus 64 kb/s | +1.84 pp | 34 / 22 / 1 |
| 8 kHz cutoff | +8.81 pp | 49 / 8 / 0 |

**Failure cases matter.** The 21 losses came from four recordings. The largest was AAC at 64 kb/s on 390140. Clip 202130 lost 0.29 pp on average at 12–20 kHz. Two variants of 560021 had low alignment confidence and remain in the panel. Removing that entire recording as a sensitivity check gives 3.65 pp in place of 3.59. No user media, speech recordings from the desktop, commercial games or hardware listening sessions contributed to these figures.

- On the 87 unencoded controls, Air 2 left 70 at the numerical floor. Three edits exceeded −60 dB relative RMS. The largest was −46.31 dB. The largest weak-treble variant edit was −39.55 dB.
- Across all 1,392 rows, Air 2 introduced zero sample overs. Classic introduced 67. This compares standalone synthesis before EQ and the final stereo sample guard. It says nothing about intersample peaks after conversion.
- See [how the manifests were checked](../model/adaptive/README.md#additional-recordings-for-the-window-study) and [repeat the summaries without audio](../training/README.md#inspect-the-results-without-downloading-audio). All panels here are exposed. Repeating a score on this audio cannot validate a new design independently.

### Does the 65 ms model help?

[Listen to the two models](https://rexllz.github.io/hifi-curve/listening-lab.html) on the same passage. The 65 ms candidate has 669,208 coefficients and reads 60 ms ahead. Its comparison with the desktop network includes changes to features, capacity and delay. Keeping extra video buffering would require a clear benefit. The [checkpoint, decision rule and two new manifests](https://github.com/rexllz/hifi-curve/tree/7f1eef2/training/studies) were fixed before this comparison.

The [44-recording panel](../model/adaptive/supplementary.txt) has 34 sufficiently bright references and 510 degraded examples in the main comparison. The earlier development advantage for the larger model failed to transfer.

| Band | Model | Mean paired gain | Improved / small / worse | Worst change |
| --- | --- | ---: | ---: | ---: |
| 12–20 kHz | [5 ms](results/adaptive/current-supplementary.csv) | 2.40 pp | 213 / 267 / 30 | −174.41 pp |
| 12–20 kHz | [65 ms](results/adaptive/candidate-supplementary.csv) | 2.17 pp | 208 / 268 / 34 | −123.27 pp |
| 8–20 kHz | 5 ms | 1.62 pp | 172 / 323 / 15 | −23.86 pp |
| 8–20 kHz | 65 ms | 1.56 pp | 174 / 318 / 18 | −16.32 pp |

The added delay changed the two band means by −0.230 pp (−1.312 to +0.638) and −0.064 pp (−0.259 to +0.082). Both models added zero sample overs. The numbers of clean edits above −60 dB were two and three. The worst individual loss was smaller for the larger model, but it had more losses overall and failed the decision rule. It stays in the offline listening lab.

A particularly difficult example was 687460 at MP3 48 kb/s. The unencoded upper band lay 51.54 dB below total energy. After the 5 ms model, normalized band error increased from 99.90% to 274.31%. A small reference denominator magnifies changes, and a strong synthetic addition can be wrong. Air stays opt-in. Compare at matched loudness and keep EQ alone or direct playback if you hear added grit.

### Independent reserve after the revision

We froze the causal renderer at [881aced](https://github.com/rexllz/hifi-curve/tree/881aced) before scoring the reserve, using the same network as in the original test. This set has 29 different uploaders and 464 rows. The main comparison covers 20 treble-bearing references × 15 degraded versions. The nine weak-treble references and all 29 unencoded controls stay in both files. See [the definitions below](#original-air-2-evaluation). These data are now exposed.

| Band | Renderer | Median dry → wet error | Mean paired gain | Improved / small / worse | Worst change |
| --- | --- | ---: | ---: | ---: | ---: |
| 12–20 kHz | [Original](results/adaptive/original-reserve.csv) | 72.91 → 69.18% | 2.99 pp | 136 / 151 / 13 | −21.21 pp |
| 12–20 kHz | [Revised](results/adaptive/revised-reserve.csv) | 72.91 → 69.38% | 2.75 pp | 124 / 166 / 10 | −19.99 pp |
| 8–20 kHz | Original | 50.71 → 49.89% | 1.79 pp | 119 / 174 / 7 | −8.41 pp |
| 8–20 kHz | Revised | 50.71 → 50.38% | 1.67 pp | 98 / 195 / 7 | −8.55 pp |

The revision reduced the number of 12–20 kHz regressions, with fewer improvements as well. Its average gain **fell** by 0.239 pp in that band and by 0.120 pp over 8–20 kHz. In 10,000 paired recording resamples, the middle 95% of differences ranged from −0.611 to +0.083 pp and −0.282 to +0.018 pp respectively. The development gain did not carry over reliably. These recordings cannot establish that the revision sounds better.

- In 12–20 kHz, the revised renderer improved 19 of 20 recording means. All ten material regressions were variants of one recording (514674). Inspect the clean control as well as the coded versions. Air can add harmonics where a recording is naturally dark.
- MP3 at 64 kb/s had 16 improvements and four small changes. Opus at 96 kb/s had 19 small changes and one regression. A sample rate or a codec name alone tells little about the likely benefit.
- With the revised renderer, 23 of 29 unencoded controls stayed at the numerical floor. Two edits exceeded −60 dB relative RMS, with a largest edit of −50.57 dB. The largest edit on weak-treble degraded variants was −44.27 dB. Neither renderer introduced new above-full-scale samples before EQ in this panel.
- Keep Air optional. Use EQ by itself when stable tonality matters and compare against the same passage with Air off.

### Original Air 2 evaluation

This historical panel uses the original renderer at [db4d2d0](https://github.com/rexllz/hifi-curve/tree/db4d2d0).

The [manifest](../model/adaptive/sources.txt) assigns 202 recordings to training, 29 to development, 26 to testing and 29 to reserve. Test uploaders are disjoint from training and development. Only training rows contribute gradients. Development was used for checkpoint and renderer decisions, so it is optimistic evidence. The test was run after selecting the checkpoint and renderer. The original evaluation did not use the reserve.

We evaluated all **416** test combinations at 48 kHz. Each recording supplies one unencoded reference control and 15 degraded variants. Eight references had very little energy at 12–20 kHz, below −55 dB relative to the total spectrum. Their 120 degraded variants are reported separately because dividing by a nearly empty reference band can magnify small edits. The remaining **18 recordings** supply 270 degraded variants. They are correlated within each recording.

Each error is 100 times the L2 distance between test and reference spectral magnitudes, divided by the reference magnitude norm in the band. We pool channels and windows using 2,048-sample symmetric Hann windows, 512-sample hops and no edge padding. We flush and remove the 240-frame Air delay. We use the common duration without aligning the codec to maximize a score. The measurements are before EQ and the final sample guard. Lower error means closer magnitudes. Error may exceed 100%. This metric ignores phase and cannot establish audibility, preference or losslessness.

A gain of at least one percentage point counts as improved. A loss of that size counts as worse. The threshold groups small changes and has no perceptual interpretation.

| 12–20 kHz, same 270 variants | Median error | Improved | Smaller change | Worse | Mean paired gain |
| --- | ---: | ---: | ---: | ---: | ---: |
| Decoded input | 73.34% | — | — | — | — |
| [Classic](results/adaptive/classic.csv) | 73.19% | 2 | 268 | 0 | 0.06 pp |
| [Linear predictor with Adaptive renderer](results/adaptive/linear.csv) | 71.33% | 128 | 124 | 18 | 2.26 pp |
| [Adaptive](results/adaptive/adaptive.csv) | 70.41% | 146 | 122 | 2 | 3.86 pp |

The median of the 270 paired gains is **1.42 pp**. Each of the 18 recordings improved on average over the 15 variants. Removing one recording at a time gave mean gains of 3.61–4.05 pp. This checks sensitivity to a single recording. It does not give a population confidence interval. Classic changes both the estimator and the renderer. The linear comparison better isolates the value of the larger network.

| Selected condition | Median input error | Median Adaptive error | Improved / small / worse |
| --- | ---: | ---: | ---: |
| MP3 48 kb/s | 99.99% | 92.65% | 16 / 2 / 0 |
| MP3 64 kb/s | 99.99% | 91.27% | 16 / 2 / 0 |
| MP3 96 kb/s | 73.74% | 65.46% | 17 / 1 / 0 |
| AAC 96 kb/s | 67.87% | 60.65% | 17 / 0 / 1 |
| AAC 160 kb/s | 38.51% | 38.51% | 0 / 18 / 0 |
| Opus 48 kb/s | 65.85% | 65.85% | 0 / 18 / 0 |
| Opus 96 kb/s | 50.30% | 50.30% | 0 / 18 / 0 |
| AAC 96 → Opus 64 kb/s | 70.99% | 68.66% | 11 / 6 / 1 |
| 16 kHz PCM → 48 kHz | 100.00% | 90.91% | 18 / 0 / 0 |

### Failure cases and controls

- Both 12–20 kHz regressions of at least 1 pp came from recording 544331, for AAC 96 and its Opus transcode. The largest loss was 1.73 pp. There was little benefit on Opus alone. Even improved MP3 examples retain large errors.
- Scoring **8–20 kHz** on the same variants gives 122 improved, 145 smaller changes and 3 worse. Median error fell from 52.15% to 50.96%. The three regressions came from recording 383384. The worst was 7.15 pp. An intentional cutoff is particularly difficult to distinguish from damage.
- On 23 of 26 unencoded controls the difference was at the numerical floor. The other three edits had RMS levels at or below −75.41 dB relative to input. The largest edit across 120 weak-treble variants was −79.76 dB. On [development audio](results/adaptive/dev.csv) a clean edit reached −41.06 dB and a weak-treble edit reached −36.73 dB. A quiet reference alone is no guarantee of transparency.
- Adaptive added no new above-full-scale samples in this test. The measurement excludes EQ, true peaks and any later conversion. Extreme gains may still distort. No headphones, hardware DAC, live game or listener preferences were evaluated in this test.

### Additional training for longer buffers

After the [84 fits comparing context and width](../training/studies/README.md), we trained [four second-stage gain estimators](../training/studies/calibration.md) on the same training pool. The second stage shapes the high frequencies generated by the first. A separate test with 38 new recordings found lower average errors in both bands, with fewer losses at the 1 pp threshold. The worst 8–20 kHz loss deepened by 1.15 pp, beyond the predefined limit. This study remains offline. Its 38 recordings are separate from the main results above. The installation keeps the 5 ms model at 48 kHz.

### Centered context for a longer listening trial

An [eight-run follow-up](../training/studies/context.md#outcome-on-the-40-new-recordings) passed the prespecified comparison on a new 40-recording panel. Its second network checks the proposed addition against four future windows. It reduced average 12–20 kHz magnitude error by another 0.429 percentage points across 555 qualifying cases, with a median paired difference of 0.00 points. Thirteen cases worsened by at least one point relative to regular Air 2. Choose **Film** in the session controls, or run `hifi-curve run eq-air --film` in the foreground. Stop with Ctrl+C. Normal Air 2 remains the low-delay choice. The separate [Film implementation](../src/film.rs) shapes the proposed edit while the original stays in its own delay line. No microphone, GPU or runtime model downloads are needed.

Film uses **90.33 ms** of DSP delay at 48 kHz, **93.67 ms** at 44.1 kHz and about **92 ms** on the higher supported clocks. This includes the first stage and any conversion filters in the correction path. A held model preserves this timing for seamless dry or EQ playback within the session. The delay also affects games and browser audio. Check sync with a talking face before settling on this trial. [Timing measurements](integration.md#film-timing) separate the filter from graph scheduling.

A later [check on 370 recordings](../training/studies/reduce.md#outcome) tried restricting a third network to reducing Film's proposed edits. It helped some artificially filtered examples but increased average 8–20 kHz error on the ordinary inputs in all three panels. It is excluded from playback.

### Continuous film mixes

On [two full shorts and one trailer](../training/studies/soundtracks.md#results), both systems reduced 12–20 kHz error on the low-rate MP3 and AAC encodes. Film had slightly lower average error on one soundtrack and slightly higher average error on the other two. Across 528 encoded sections, Film beat Air 2 by at least one percentage point on four and fell behind by at least one on six. The ordinary 5 ms path is the first choice even for movies. These are small case studies with no test of dialogue intelligibility or lip sync.

### Compressed inputs with high frequencies still present

In a [separate study with 16 fits](../training/studies/fullband.md#external-results), a network redistributed existing upper-band energy on a decoded input with no clear cutoff. It reduced mean 12–20 kHz magnitude error by 1.27 pp on Opus at 48 kb/s and 0.72 pp at 96 kb/s across 32 qualifying recordings. The median change across all 15 conditions was zero. This measures the standalone experimental model against decoded input.

A [broader check](../training/studies/fullband.md#rechecking-the-earlier-panels) found eight losses of at least one percentage point and a change to an unencoded control above the study limit. This checkpoint remains offline.

A [separate damage detector](../training/studies/detector.md#outcome) still made mistakes on isolated percussion. Another [36 smaller shapers](../training/studies/compact.md#decision) fell short of the development goal for Opus. These alternatives remain offline.

### When a player reports a low sample rate

A [12-run study](../training/studies/pcm.md#outcome) tested three declared input rates with identical 48 kHz graph samples. On 196 eligible earlier recordings, the existing Air 2 reduced 12–20 kHz error by 6.01 and 7.80 percentage points on average at 16 and 22.05 kHz. At 32 kHz error increased by 0.57 points on average. Individual results varied widely. Both a less restrictive gate and a specialist network failed the loss limits. The [live conversion check](integration.md#player-sample-rates) separately exercises real playback links.

### A check against listening data

The [ODAQ analysis](../training/studies/odaq.md) compares the metrics with existing human scores for 17 groups of audio samples. On five processing conditions per group the mean within-group rank correlation was 0.377 for negative 12–20 kHz error, 0.482 for 8–20 kHz and 0.641 for a broader log-band measure. The relative order changes on the music subset. Neither Air 2 nor Film was in the original listening test. On the same inputs the renderers both reduced average error for the deliberately low-pass anchors. On the other 85 conditions both increased mean error in the high bands, especially on a jazz track cut at 12 kHz. Prefer a level-matched listening comparison for deciding whether to keep either effect.

## Real-time budget

For a [live EQ stress test](results/adaptive/live-eq-cpu.csv), run `target/release/examples/bench --adaptive --retune` and `target/release/examples/bench --film --retune` three times each. The benchmark includes the relative signal meter and changes the target on every block, interrupting the previous blend. It times the worker including curve reads and updates, excluding the controller. Across six clocks and 777,078 blocks, the largest mean time for any run and clock was 2.20% of the block budget. The slowest single block used 21.43% or less. No block missed its budget here. See the [separate loopback checks](integration.md#changing-eq-during-playback) for audible-path continuity.

Three warm release runs on Linux x86-64 exercised active synthesis and EQ. The [first run](results/adaptive/cpu.csv) covers 129,513 blocks across six supported clocks. The table uses this first run. No block in the [combined 388,539 measurements](results/adaptive/cpu-repeat.csv) exceeded its duration. The slowest block across the three runs took 259.21 µs. Wall-clock compute time here excludes the audio server, drivers and device queues.

| Graph clock | Block frames | Mean compute | p99 | Fraction of one core's time | Added DSP delay |
| --- | ---: | ---: | ---: | ---: | ---: |
| 44.1 kHz | 128 | 34.19 µs | 51.93 µs | 1.18% | 8.34 ms |
| 48 kHz | 128 | 22.20 µs | 39.94 µs | 0.83% | 5.00 ms |
| 88.2 kHz | 256 | 36.77 µs | 54.56 µs | 1.27% | 6.67 ms |
| 96 kHz | 256 | 34.62 µs | 52.43 µs | 1.30% | 6.67 ms |
| 176.4 kHz | 512 | 50.06 µs | 67.93 µs | 1.72% | 6.67 ms |
| 192 kHz | 512 | 48.01 µs | 65.87 µs | 1.80% | 6.67 ms |

The [private graph test](results/adaptive/timing.csv) measured 2.67 ms direct versus 7.67 ms with Adaptive at 48 kHz and 128 frames. At 192 kHz and 1,024 frames it measured 5.33 versus 12.00 ms. The same fixture checks browser and SDL playback, a 39 kHz pilot in the dry path, output changes, simulated Bluetooth and call exclusions. A 10 kHz low-pass demo exercises the detector while source and output both report 48 kHz.

Three additional [Film runs](results/adaptive/film-cpu.csv) used the same probe, 388,539 timed blocks and no late blocks on this host. Run `cargo run --locked --release --features neural --example bench -- --film`. The first 48 kHz measurement averaged 31.89 μs of a 2,667 μs block budget, with p99 at 76.94 μs. Buffering for future evidence dominates Film's latency. Callback tests also exercise active synthesis, reset and route changes without heap operations at all six rates.

### Training throughput and playback latency

In a same-machine comparison the full dropout fit took **134.62 s on CPU and 37.03 s on Vulkan**, a 3.64× throughput ratio. This includes validation across 16 epochs and excludes data preparation, startup and the speed probe. The 2,048-row training batch can keep many GPU execution units busy. The playback path needs a single 24-value prediction back in time to render one hop.

We also timed [five unpaced runs](results/adaptive/inference.csv) of the same frozen network with one input at a time. Each run uses 256 warmups followed by 4,096 timed calls with fixed synthetic feature vectors. CPU time covers the portable network forward pass. The test-only Vulkan kernel keeps the weights resident and includes feature upload, four dispatches, output transfer and synchronization. The maximum difference in raw output across both backends was 0.00002289. Feature extraction, FFT, synthesis, EQ and server scheduling are outside this comparison.

| One prediction | Median of run medians | Median of run p99 | Largest observed | Calls over 2.5 ms |
| --- | ---: | ---: | ---: | ---: |
| CPU | 16.93 µs | 21.39 µs | 110.87 µs | 0 / 20,480 |
| Vulkan | 57.27 µs | 156.76 µs | 2,080.36 µs | 0 / 20,480 |

These are local results for a synchronous implementation, with no game load or guarantee about other hardware. Keeping the CPU path avoids queue waits in the playback callback. The optional Vulkan dependency stays in the training workspace.

Use the [integration and timing commands](design.md#reproduce) to test a different machine. See the [model card](../model/adaptive/README.md) and [training guide](../training/README.md) for provenance, optional GPU fitting and commands to regenerate the tables.
