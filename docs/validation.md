# Hi-Fi Curve 0.2 validation

This page documents an older release. See [Air 2](adaptive.md) and [playback checks](integration.md) for the current source build.

The aim of this release is to reduce unwanted high-frequency synthesis. The fixed tone, default profile and [1,768 learned parameters](../model/README.md) are unchanged. The new gate checks for a locally abrupt cutoff at 200 Hz resolution in the existing FFT. It requires sustained energy immediately below the edge and a quiet region above it. The gate scales an optional residual. Balanced continues to process stereo playback even when no cutoff is present.

## New recordings

[Raw scores](results/holdout.csv) cover 32 recordings from distinct uploader handles, ten conditions per recording. We fixed the [manifest](../model/holdout.txt) before measuring it. We followed the [older sampling method](method.md) in reverse Git blob order, excluding previously used uploader handles, including the older audit. See [source checks](../model/PROVENANCE.md). No checkpoint or gate changes followed scoring.

Each cell below averages the per-recording mean absolute error in relative 12–20 kHz band levels, in dB. Lower is closer to the reference. Dry uses the decoded input. Linear and Air use the same gate and rendering path with different predictors. Scores isolate synthesis before tone and peak processing. The last column counts reductions greater than 0.1 dB against dry to exclude tiny numerical changes. This threshold has no implied perceptual significance.

| Input, kb/s | Dry | Linear | Air | Reduction > 0.1 dB |
| --- | ---: | ---: | ---: | ---: |
| Unencoded | 0.000 | 0.000 | 0.000 | 0/32 |
| AAC 64 | 13.785 | 13.429 | 13.178 | 19/32 |
| AAC 96 | 11.699 | 11.191 | 10.751 | 20/32 |
| AAC 160 | 4.203 | 4.148 | 4.065 | 8/32 |
| MP3 96 | 14.159 | 13.886 | 13.545 | 18/32 |
| Opus 64 | 2.934 | 2.934 | 2.934 | 0/32 |
| Opus 96 | 2.453 | 2.453 | 2.453 | 0/32 |
| Opus 160 | 1.052 | 1.052 | 1.052 | 0/32 |
| AAC 96 → Opus 96 | 11.519 | 11.500 | 11.479 | 4/32 |
| AAC 96 mixed with intact audio | 4.602 | 4.518 | 4.369 | 3/32 |

Counting any reduction gives 26/32 for AAC 96, as in the listening room. One unencoded example increased by 0.000209 dB. Equal rounded scores do not establish identical samples. The largest increase over dry on this panel was 0.001045 dB. Most Opus and mixed signals gain little here. Repeated encodes share source material. These scores cannot predict listener preference, distinguish an intentional low-pass from codec damage or establish generalization to a particular game.

## Regression panel

We used failures on the [older audit](results/predictors.csv) to develop the new gate. These [reruns](results/regression.csv) are regression evidence. Compare rows where `split=audit` by recording ID and condition. Count `air_error - dry_error > 1` across all ten conditions.

| Measurement | 0.1 | 0.2 |
| --- | ---: | ---: |
| Cases worse by over 1 dB | 20/320 | 5/320 |
| Worst increase, dB | 10.887 | 3.279 |
| Unencoded mean, dB | 0.466 | 0.049 |
| Opus 96 mean, dB | 2.914 | 2.542 |
| AAC 96 mean, dB | 9.224 | 10.440 |

The trade-off is weaker correction on some AAC material. Recording 148457 still regresses on Opus 64. Recording 263774 still regresses by over 1 dB on unencoded, MP3 96, Opus 96 and Opus 160 inputs. Keep Air off for general listening unless you prefer it in a matched comparison.

## Playback and reproduction

The [30 timing measurements](results/timing-0.2.csv) use an isolated server with a virtual output and in-memory Rust playback and capture clients. Disk I/O stays outside their real-time callbacks. The test compares simultaneous dry and processed samples, verifies declared delay and checks the waveform against the Rust engine. At 48 kHz and 128, 256 and 512 frames, additional DSP delay was 0 frames for Game, 56 for Balanced and Reference and 296 for Air. These figures exclude hardware, Bluetooth and application latency. The same session exercised Firefox with SDL over native PipeWire and PulseAudio, device changes, simulated Bluetooth eligibility and a 192 kHz virtual sink.

Use the [model commands](../model/README.md) for both CSV panels and the [integration commands](results.md) for the browser matrix. Read the [column definitions](method.md) before aggregating. The older report also includes separate ALSA and XAudio2 probes. No commercial game or controlled human preference test was used for this release.
