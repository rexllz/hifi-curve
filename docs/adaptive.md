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
| `run air-only` or `run eq-air` | Uses Classic Air. Add `--high-rate` for Classic across supported rates. |
| [Dashboard or Noctalia](controls.md) | Select **Auto setup** with Air off. With Air on, compare **Classic** and **Air 2**. EQ and Air can each be disabled. |

To compare the effect itself, keep volume, EQ and graph rate fixed. Use **Play 10 kHz cut** after each change. Every press restarts the same local passage. Compare with **Play original** through the same route. An ABX test can reveal an audible difference. Test preference separately. Changing the filter profile may briefly interrupt playback.

## How the decision is made

1. The host follows active links, negotiated PCM formats and output changes. It supplies a lone input's PCM rate when known. A mixer upstream can hide the number of actual applications. No microphone or application names are needed.
2. The engine analyzes a 48 kHz copy with 5 ms windows every 2.5 ms. It tracks roughly 60 ms of previous spectral energy, looking for a sustained drop around 7–16 kHz. An edge near the Nyquist limit of a low-rate source is supporting evidence. An intact wide spectrum, silence or a weak donor can prevent synthesis.
3. The [network](../model/adaptive/README.md) estimates twelve clean band levels and twelve deficit scores over 8–20 kHz. It runs only when the signal and device permit a correction. A stereo-linked renderer shifts existing bins, checks local deficits and limits the total power of the addition. Its 12 ms attack and 40 ms release affect the synthetic component. No extra future samples are required for the trailing estimates.
4. The original signal stays at the graph rate, delayed to match the added signal. When there is little sample headroom, the renderer reduces the contribution it adds. The separate final stereo overflow guard can still act on above-full-scale audio, including EQ boosts. No fixed trim or full-band lookahead limiter is used by the independent effects.
5. The wired rate preference asks PipeWire for the highest advertised stereo candidate among 192, 176.4, 96 and 88.2 kHz. PipeWire can decline. Bluetooth keeps its negotiated transport. Processing an existing high-rate signal preserves the native dry path. A higher output clock alone cannot fill in missing musical information.

| Playback situation | Effect on synthesis |
| --- | --- |
| Wired stereo | Up to 20 kHz. A lower known device clock caps the highest complete band to 46% of its sample rate, rounded down to whole kHz. |
| Bluetooth stereo | Up to 18 kHz and 72% of the usual target gain. This is a conservative policy across codecs. |
| More than one active contributor | Air 2 waits. EQ remains available. Concurrent direct streams on the same output also suspend synthesis. |
| Uncertain route, communication playback or unknown source rate | Air 2 waits. Only the original delayed samples and any selected EQ continue. |
| Headset call profile, mono, surround or excluded sink | No filter attached. Check the transport before diagnosing synthesis. |
| Unsupported Air clock | The current effects fall back to EQ only or direct DSP passthrough, as appropriate. |

### Reading the live status

The top-level `stream_rates_hz`, `filter_rate_hz`, `rate_hz` and `air_model_rate_hz` refer to the application formats, estimated processing clock, device PCM rate and analysis rate respectively. `adaptive` reports selection. `air_status` is null while unavailable, including when the route is idle. During playback it includes the following fields.

| Field | Interpretation |
| --- | --- |
| `state` | `quiet`, `no-gap`, `uncertain`, `device-limit` or `extending` on the latest analysis hop |
| `edge_hz` | Approximate spectral edge in 200 Hz steps when detected |
| `ceiling_hz` | Policy limit for added content on this output |
| `activity_percent` | Roughly 200 ms of smoothed activity. A value of 100 means synthesis ran on nearly every recent hop. It says nothing about added volume. |
| `tracked_streams`, `mixed`, `source_hz` | Active contributors to the filter and the single-source format when available. Multiple sources leave the source rate null. |
| `wireless`, `device_hz` | Transport flag and negotiated output format observed by the worker |

A route revision prevents a late reading from a previous player being attached to the next one. The controller also checks current links and the observed route before displaying a live result. They cannot identify headphones behind an analog amplifier or read the final acoustic response. A hardware display and the server's PCM rate may differ.

## Held-out recordings

The [manifest](../model/adaptive/sources.txt) assigns 202 recordings to training, 29 to development, 26 to testing and 29 to reserve. Test uploaders are disjoint from training and development. Only training rows contribute gradients. Development was used for checkpoint and renderer decisions, so it is optimistic evidence. The test was run after selecting the checkpoint and renderer. The reserve is unscored.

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

## Real-time budget

One warm release run on Linux x86-64 exercised active synthesis and EQ. [Raw CPU data](results/adaptive/cpu.csv) cover 129,513 blocks across six supported clocks. No block in this unpaced test exceeded its duration. Wall-clock compute time here excludes the audio server, drivers and device queues.

| Graph clock | Block frames | Mean compute | p99 | Fraction of one core's time | Added DSP delay |
| --- | ---: | ---: | ---: | ---: | ---: |
| 44.1 kHz | 128 | 34.79 µs | 53.70 µs | 1.20% | 8.34 ms |
| 48 kHz | 128 | 22.50 µs | 40.66 µs | 0.84% | 5.00 ms |
| 96 kHz | 256 | 34.95 µs | 52.76 µs | 1.31% | 6.67 ms |
| 192 kHz | 512 | 49.02 µs | 68.62 µs | 1.84% | 6.67 ms |

The [private graph test](results/adaptive/timing.csv) measured 2.67 ms direct versus 7.67 ms with Adaptive at 48 kHz and 128 frames. At 192 kHz and 1,024 frames it measured 5.33 versus 12.00 ms. The same fixture checks browser and SDL playback, a 39 kHz pilot in the dry path, output changes, simulated Bluetooth and call exclusions. A 10 kHz low-pass demo exercises the detector while source and output both report 48 kHz.

### Training throughput and playback latency

In a same-machine comparison the full dropout fit took **134.62 s on CPU and 37.03 s on Vulkan**, a 3.64× throughput ratio. This includes validation across 16 epochs and excludes data preparation, startup and the speed probe. The 2,048-row training batch can keep many GPU execution units busy. The playback path needs a single 24-value prediction back in time to render one hop.

We also timed [five unpaced runs](results/adaptive/inference.csv) of the same frozen network with one input at a time. Each run uses 256 warmups followed by 4,096 timed calls with fixed synthetic feature vectors. CPU time covers the portable network forward pass. The test-only Vulkan kernel keeps the weights resident and includes feature upload, four dispatches, output transfer and synchronization. The maximum difference in raw output across both backends was 0.00002289. Feature extraction, FFT, synthesis, EQ and server scheduling are outside this comparison.

| One prediction | Median of run medians | Median of run p99 | Largest observed | Calls over 2.5 ms |
| --- | ---: | ---: | ---: | ---: |
| CPU | 16.93 µs | 21.39 µs | 110.87 µs | 0 / 20,480 |
| Vulkan | 57.27 µs | 156.76 µs | 2,080.36 µs | 0 / 20,480 |

These are local results for a synchronous implementation, with no game load or guarantee about other hardware. Keeping the CPU path avoids queue waits in the playback callback. The optional Vulkan dependency stays in the training workspace.

Use the [integration and timing commands](design.md#reproduce) to test a different machine. See the [model card](../model/adaptive/README.md) and [training guide](../training/README.md) for provenance, optional GPU fitting and commands to regenerate the tables.
