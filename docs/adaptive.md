# Air 2 and Film

Air 2 (Adaptive Air) is a CPU effect for the normal stereo playback route on Linux. It estimates where treble drops away, checks the output bandwidth and adds a small synthetic signal where the model expects a deficit. It can react to a 10 kHz low-pass in a stream already decoded to 48 kHz. It cannot identify the original codec or bitrate, determine artistic intent, undo all compression artifacts or reproduce the missing waveform.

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
| [Dashboard or Noctalia](controls.md) | Select **Air** (Classic), **Air+** (Air 2) or **Film**. Select the same button again to turn off Air. EQ stays independent. |

To compare the effect itself, keep volume, EQ and graph rate fixed. Expand **Demo** and press **Play 10 kHz cut** after each change. Every press restarts the same local passage. Compare with **Play original** through the same route. An ABX test can reveal an audible difference. Test preference separately. Changing the filter profile may briefly interrupt playback.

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

After 60 ms of silence, Air 2 discards its spectral history. The activity display keeps fading over the usual 200 ms. A change of route or mode clears the reading immediately. When switching back from EQ alone, measurement waits for the new mode’s full delay.

`hifi-curve status --json` preserves the latest detector hop. `hifi-control status` describes recent playback. It can show `extending` through a short quiet or uncertain hop when a current verified route has both recent activity and a measured edit. It never carries a measurement across a hold, timing conflict, idle player or route revision. The two windows advance in different steps, so a boundary can differ by one update.

For context, the [87-recording check](#final-87-recording-check) also measured differences over *whole clips*. Among the 57 qualifying recordings, the median addition was 38.94 dB below input at MP3 64 kb/s and 45.22 dB below at AAC 96 kb/s. At AAC 160 and Opus 96 the median was at the numerical floor. Across all 855 damaged examples, 444 edits were at least 60 dB below input, including unchanged clips. To repeat, group [the rows](results/adaptive/revised-independent.csv) with `ref12_db >= -55` and `case != clean` by case and take the median of `delta_db`. These levels measure the size of an edit. Only a comparison with a reference can measure its error.

A route revision prevents a late reading from a previous player being attached to the next one. The controller also checks current links and the observed route before displaying a live result. They cannot identify headphones behind an analog amplifier or read the final acoustic response. A hardware display and the server's PCM rate may differ.
## Measurements

Positive changes mean lower spectral error in percentage points (pp). Counts group changes of at least one point. This threshold has no known relation to preference. Results compare processed audio with its own decoded input against the same clean recording.

### Final 87-recording check

Each of [87 independent recordings](../model/adaptive/independent.txt) supplied one clean control and 15 degraded variants. **57 recordings** had enough reference treble for a relative comparison. The [Air 2 report](results/adaptive/revised-independent.csv) and [Classic report](results/adaptive/classic-independent.csv) keep all the rows.

| Band and renderer | Median dry → wet error | Mean paired gain | Improved / small / worse | Worst change |
| --- | ---: | ---: | ---: | ---: |
| 12–20 kHz [Classic](results/adaptive/classic-independent.csv) | 69.25 → 68.87% | 0.08 pp | 14 / 841 / 0 | −0.03 pp |
| 12–20 kHz [Air 2](results/adaptive/revised-independent.csv) | 69.25 → 66.38% | 3.59 pp | 392 / 442 / 21 | −10.55 pp |
| 8–20 kHz Classic | 48.59 → 48.59% | 0.04 pp | 5 / 850 / 0 | −0.01 pp |
| 8–20 kHz Air 2 | 48.59 → 47.09% | 1.97 pp | 329 / 514 / 12 | −4.76 pp |

The median paired improvement at 12–20 kHz was **0.42 pp**. Air 2 reduced mean error on 56 of 57 recordings. A whole-recording bootstrap gave a 95% interval of +2.84 to +4.35 pp for the mean. Repeated encodes from one recording are correlated.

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

On the 87 unencoded controls, Air 2 left 70 at the numerical floor. Three edits exceeded −60 dB relative RMS. The largest was −46.31 dB. The largest weak-treble variant edit was −39.55 dB.

### Film

Film adds a second model to Air 2. It can attenuate a proposed addition or strengthen it using upcoming audio. Its total DSP delay is 90.33 ms at 48 kHz and remains on the filtered path while synthesis waits. Use regular Air 2 for games and for any video where the sound lags.

Film can reject the entire proposal for a window. A rejected window contributes exactly zero, while neighboring accepted windows can still overlap it. For accepted proposals, only the 8–20 kHz synthesis bins below the route ceiling enter the inverse transform. The delayed original has its own buffer.

The results below describe the published 0.4.0 renderer. The stricter handling of rejected windows and out-of-band bins in the source build uses the same weights. Its listening effect has not been measured separately.

Among [40 additional recordings](../model/adaptive/context.txt), 37 supplied 555 eligible damaged versions. Mean 12–20 kHz improvement over the decoded input was 2.287 pp with [Air 2](results/adaptive/live-context.csv) and 2.716 pp with [Film](results/adaptive/centered-context.csv). Film gained 0.429 pp on average relative to Air 2, with a 95% recording bootstrap interval of +0.132 to +0.823. The median difference was zero. At a one-point threshold, 47 versions improved, 495 changed little and 13 got worse.

Across [three full soundtracks](results/adaptive/soundtracks.csv) with eight encodes each, Film had lower average error on one mix and higher error on two. [Try a matched comparison](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) before choosing the extra delay. [Playback checks](integration.md#picture-and-sound-in-a-browser) describe timing on virtual devices.

### Low-rate inputs

For [48 independent recordings](../model/adaptive/narrow.txt), a conversion to 16, 22.05, 32, 18.915, 27.013 or 30.810 kHz preceded conversion to 48 kHz with PipeWire's `spa-resample -q 4`. The renderer received the original input rate. This test covers a player declaring a low **input** rate on a stereo output. A headset using a narrow call **output** is excluded.

36 recordings passed the reference screen, providing 216 pairs. Positive numbers mean lower spectral error relative to the same decoded input. Counts group changes of at least one percentage point.

| Rates | Renderer | Mean gain at 8–20 kHz | Mean at 12–20 kHz | Median at 12–20 kHz | Improved / small / worse at 12–20 kHz |
| --- | --- | ---: | ---: | ---: | ---: |
| 16 / 22.05 / 32 | Air 2 | +4.52 | −12.15 | +3.46 | 85 / 17 / 6 |
| 16 / 22.05 / 32 | Film | +4.62 | −13.25 | +3.55 | 86 / 16 / 6 |
| Other three | Air 2 | +1.82 | −21.47 | +1.93 | 67 / 34 / 7 |
| Other three | Film | +2.09 | −23.65 | +2.33 | 70 / 33 / 5 |
| All six | [Air 2](results/adaptive/narrow-bundled.csv) | +3.17 | −16.81 | +2.68 | 152 / 51 / 13 |
| All six | [Film](results/adaptive/narrow-film.csv) | +3.36 | −18.45 | +2.95 | 156 / 49 / 11 |

**One vocal sample reversed the mean.** Recording 623055 had very little treble (−54.93 dB relative to the whole spectrum), just above the inclusion threshold. At 27.013 kHz its 12–20 kHz error rose from 35.58% to 1,252.30% with Air 2. This ratio is especially sensitive to faint reference bands. The broader 8–20 kHz error also rose, from 1.23% to 29.37%. The table includes the recording. Leaving it out raises the 12–20 kHz means to +4.45 and +4.82 pp. No new sample overflows were counted in the 288 tests per renderer. If vocals become sharp, turn off Air and keep your EQ.

### Listening

Each error is 100 times the L2 distance between test and reference spectral magnitudes, divided by the reference magnitude norm in the band. We pool channels and windows using 2,048-sample symmetric Hann windows, 512-sample hops and no edge padding. The comparison compensates the delay of each renderer. We use the common duration without aligning the codec to maximize a score. The measurements are before EQ and the final sample guard. Lower error means closer magnitudes. Error may exceed 100%. This metric ignores phase and cannot establish audibility, preference or losslessness.

The reference screen requires 12–20 kHz energy at least −55 dB relative to total spectral energy. Apply it to both bands. In a [separate listening dataset](../training/references.md#listening-scores), listeners rated other processed sounds. These results cannot establish a listener preference between Air 2 and Film. The [listening room](browser.md) supports level matching, a preference test and a separate ABX test.

## Processing delay

At 48 kHz, EQ adds no buffering, Classic and Air 2 add 240 frames and Film adds 4,336. These figures exclude application, device, transport and server buffering. See [all six rates](design.md#multirate-air), [CPU measurements](results/adaptive/film-cpu.csv), [live EQ changes](results/adaptive/live-eq-cpu.csv), [the model card](../model/adaptive/README.md) and [local checks](integration.md).
