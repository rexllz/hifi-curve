# Research decisions

Review date: 2026-12-29. These are design influences and comparison points. No external network checkpoints are bundled and the paper results below were not replicated here.

## What transfers to desktop playback

| Source | Relevant finding | Decision for this implementation |
| --- | --- | --- |
| [Low-Latency Neural Models for Real-Time Music Enhancement](https://arxiv.org/abs/2607.12872), 2026 | Causal execution can be fast while quality gains depend on the degradation, dataset and metric. Stereo and clean-signal behavior need specific attention. | Share gains across channels, preserve the direct signal, test left/right exchange and anti-phase material, keep a clean-input panel and an unprocessed comparison. |
| [Neural-Driven Multi-Band Processing for Automatic Equalization and Style Transfer](https://dafx.de/paper-archive/2025/DAFx25_paper_81.pdf), DAFx 2025 | A processor can be described by interpretable EQ and dynamics controls. | Use fixed poles, bounded gains and slow motion on a separate analysis path. The five-band controller here is deterministic and uses no trained compressor. |
| [Fast and Flexible Audio Bandwidth Extension via Vocos](https://arxiv.org/abs/2603.07285), 2026 | Preserving the lower band and merging an estimated upper band is useful. Reported throughput depends on hardware and input structure. | Add a small residual instead of running a full neural vocoder on every stream. Measure per-block deadlines and delay against a synchronous dry path. |
| [RESTORE](https://arxiv.org/abs/2609.28683), 2026 | A six-output model permits separate control of artifact removal and bandwidth extension. The authors' [timings](https://arxiv.org/pdf/2609.28683) use a single A100 and report a median real-time factor of 0.0195. | Keep the destructive and generative choices distinct. That throughput number cannot predict a laptop's first output time. The current release has no stem separation. |
| [Adapting offline models to a streaming context for music source separation](https://arxiv.org/abs/2609.35397), 2026 | Context, hop size and the scheduling of output determine delay in addition to computation. | Measure buffering and execution separately. Air uses 240-sample windows at 48 kHz. Its 120-sample hop does not halve the initial 240-sample buffering. |
| [Google Magenta RealTime 3](https://magenta.withgoogle.com/magenta-realtime-3) | The accompaniment system maintains streaming context and predicts 320 ms ahead to play along. | Retain bounded causal state. Predicting new musical events is inappropriate for the timing or location of an existing game sound. No accompaniment generation is used. |
| [Opus 1.6](https://www.opus-codec.org/release/stable/2025/12/15/libopus-1_6.html) | The codec itself includes a wideband-to-fullband extension feature. | A post-mix plugin does not receive the decoder's original side information. Never assume an Opus source needs the same correction as an AAC source. The held-out Opus mean regressed here. |

## Existing open-source choices

[EasyEffects](https://github.com/wwmm/easyeffects) offers a desktop effects rack for PipeWire, including EQ, convolution and dynamics. [CamillaDSP](https://github.com/HEnquist/camilladsp) offers a Rust engine for more elaborate FIR/IIR, mixing and crossover configurations. [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) addresses noise suppression and illustrates low-complexity learned filtering. These projects fit different tasks. This experiment focuses on device-following stereo playback, automatic cleanup and a small amount of optional high-band synthesis. Running multiple processors in series changes gain staging and undermines comparisons.

## Findings that changed the implementation

* The initial low-latency profile with −2 dB trim reached an estimated +2.375 dBTP on the benchmark's deliberately difficult waveform. Adding 3 dB of static headroom lowered the same probe to −0.625 dBTP with unchanged sample delay. Game still has no true-peak guarantee.
* The Air gate shares the analysis FFT with the predictor. It checks for an abrupt spectral edge, donor diversity and the recent envelope. It makes the average change to unencoded upper bands smaller, at the cost of less mean AAC recovery. There is no basis for applying this model to all playback.
* A named sink monitor could point upstream of the effect. Some provisional virtual ports were also replaced during negotiation. The integration test waits for stable port identities, then independently measures the filter input, filter output and final device monitor. This caught a test-side channel-routing error.
* A mixed bus has no reliable source labels. One compressed stream can share a device with an intact game or song. The current controller operates on the mix, so it cannot isolate just the impaired client. A future per-stream comparison needs a separate mixed-source evaluation before deployment.

## Conditions for improving the model

Keep new artist-disjoint material out of model fitting and parameter choice. Test lossless, multiple encoders, repeated transcoding, true low-pass damage, percussion, spatial cues, speech and mixed buses separately. Compare the same gain and delay against direct playback, fixed EQ, a hand rule and a linear predictor. Use a new blind listening panel alongside the spectral error and spatial controls. Require improvements across several conditions and no unacceptable clean-signal or latency regression before changing a default.
