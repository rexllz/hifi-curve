# Adaptive Air model card

Adaptive Air is an optional, causal stereo bandwidth estimator. The project trained the Air 2 and Film networks from scratch. The [MIT license](../../LICENSE) covers the original weights and code. The underlying recordings retain their respective terms. The weights contain no bundled recordings. A separate listening example uses an excerpt of “minifunk” by ADnova from the [Classic training list](../sources.txt). It is outside this adaptive manifest.

| Item | Value |
| --- | --- |
| Runtime checkpoint | [large.f32le](large.f32le), 295,384 FP32 coefficients, 1,181,536 bytes |
| Offline control | [linear.f32le](linear.f32le), 6,168 FP32 coefficients, 24,672 bytes |
| Architecture | Dense 256 → 320 → 320 → 320 → 24, leaky ReLU with slope 0.05 on hidden layers |
| Storage | Little-endian FP32. Each layer has an input-major weight matrix followed by one bias vector. |
| Analysis | 48 kHz stereo, 240-sample sine windows, 120-sample hops, trailing power estimates over about 60 ms |
| Features | 110 instantaneous and 110 trailing log powers, 22 band differences, 12 peak concentration values, side energy and temporal contrast |
| Outputs | 12 normalized clean energy levels and 12 logits for a soft deficit target. Each band spans 1 kHz from 8 to 20 kHz. |
| Use | CPU inference on a stereo playback bus, conditional on a likely high-frequency cutoff. No future music generation, source separation or voice reconstruction. |

The estimator has no access to titles, recording IDs, codec names, device names or microphones. The separate [renderer](../../src/adaptive/render.rs) uses live PCM and route evidence. It can change an intentionally filtered passage or leave an audibly damaged one unchanged. See [measurements and failure cases](../../docs/adaptive.md).

## Recording provenance

The [manifest](sources.txt) pins bytes in [SoundSafari/CC0-1.0-Music at 655388f](https://github.com/SoundSafari/CC0-1.0-Music/tree/655388f987eacf6d08d73080fcc3e727f267bfde). Each line contains split, Freesound ID, SHA-256, archived path, canonical source page, reported sample rate and source duration in seconds. On 2026-12-31, all 286 selected source pages displayed [Creative Commons Zero](https://creativecommons.org/publicdomain/zero/1.0/). File digests pin the versions that were decoded. Uploader declarations and file hashes alone cannot establish rights in every sound. Recheck the original pages before reuse.

We favored files of 3–16 MB in Git blob order within the candidate pool, kept reported rates of at least 44.1 kHz and durations of at least five seconds, and screened out likely covers, third-party broadcasts, ambiguous recordings and prior evaluation material. The pool was assigned to partitions before the last title and provenance exclusions. The published manifest defines the exact split. Archive uploader handles, source-page handles, recording IDs, archive hashes and decoded reference excerpts were checked for duplicates. The manifest reader enforces distinct IDs, hashes and both handle sets. Different accounts can share content or identify the same person. Recorded and synthesized sounds vary in quality and do not guarantee a pristine master.

| Partition | Recordings | Use |
| --- | ---: | --- |
| Train | 202 | Gradient updates only on train. About 61.7 minutes of source excerpts before derivatives. |
| Dev | 29 | Checkpoint choice, renderer tuning and comparison of training options. |
| Test | 26 | Held out until the checkpoint and renderer were selected. Reported in full. |
| Reserve | 29 | First scored after freezing the revised renderer. Excluded from fitting. |

Decode the first 20 seconds or less of each file as stereo 48 kHz float PCM. The unencoded excerpt is the target. Each excerpt supplies 16 conditions including the control. The [training guide](../../training/README.md) describes the lossy and resampling pairs. The extractor uses a stride of ten hops for train and sixteen for dev, staggering offsets by condition. It skips very quiet frames and pairs with a detected offset over two samples or a correlation below 0.30. The reference run skipped the following pairs.

| Partition | ID | Conditions |
| --- | --- | --- |
| Train | 85305 | MP3 48 |
| Train | 128105 | Opus 48, Opus 96, AAC 96 → Opus 64 |
| Dev | 347359 | Opus 48, Opus 96, AAC 96 → Opus 64 |

The fitter saw 2,266,112 training rows and 203,934 validation rows. Windows and variants from each track are correlated. Evaluation renders every condition, including any flagged pairs, without sliding the decoded signal to optimize the score. All 416 test pairs passed the time-origin check.

## Released weights

Each stage has 295,384 FP32 parameters. The Air 2 checkpoint uses 20% dropout during training and was selected at epoch four. Inference is deterministic for a given binary and stream state. The offline linear model is a reference for evaluating the neural model.

| File | SHA-256 |
| --- | --- |
| [Air 2](large.f32le) | `4dce073bd925cda962f867a2928fbbbb051dec3bf6a90cbe1aa49cc00d1e85d3` |
| [Film](film.f32le) | `3da9c998f738303cbc2ce35b50ecd53106fe216cb6259b0f7998dd22aef0e88f` |

**Film** adds [film.f32le](film.f32le), a separate dense network with another 295,384 FP32 coefficients. Its input and output meanings differ from the causal model. It estimates 12 gains and 12 confidence values to refine the original addition. The two sets of weights are incompatible. The [streaming implementation](../../src/film.rs) adds 4,096 frames of lookahead at the 48 kHz model rate. The full path costs about 90–94 ms. See the [measurements and limitations](../../docs/adaptive.md#film).

## Evaluation sources

Two audit panels use the same pinned SoundSafari archive and source-page checks. We identified music and instrument recordings with lossless containers in the approximate range 0.95–26 MB. We excluded handles seen in the earlier training material and screened titles for covers, reused media and ambiguous sources. Source pages linked to CC0. Duration, rate, source ID and digest were checked, and no decoded reference excerpt exactly matched a prior adaptive excerpt. The files vary in origin and recording quality. Identical source audio edited by different uploaders could evade these checks.

We sorted the 131 retained tracks by their file SHA-256. Positions 1, 4, 7 and so on form the [44-recording decision panel](supplementary.txt). The remaining positions form the [87-recording final check](independent.txt). Both files use `audit` so the trainer cannot select them for gradient steps. The unit test `audit_panels_are_disjoint_and_recreate_the_hash_split` checks separation across both files and the original manifest. None of these recordings is distributed with the project.

The calibration panel uses [38 more recordings](challenge.txt) from the same pinned collection, including very short instruments, percussion, bells, synthesizers and effects. We accepted reported durations of at least four seconds and file sizes up to 26 MB. The source pages indicated CC0. These 38 were kept separate from the earlier 417 recordings by ID, source and archive handles, file hash and decoded excerpt checks. Neither the 44-recording nor the 87-recording panel contributed to the new training or model selection. This extra panel tests the effect of a second stage and has a different content mix. Its scores should be reported separately.

Film uses the same 202 training recordings and 29 development recordings as the earlier experiments. Its [decision set](context.txt) contains 40 more pieces of music, instruments and effects from the same pinned archive. We limited files to 26 MB, sample rates to at least 44.1 kHz and duration to at least four seconds. We checked the source pages for CC0 declarations, reviewed titles and descriptions, and excluded ambiguous uses and credit requests. The downloaded sizes, Git blob IDs and SHA-256 digests matched. No selected ID, uploader, source handle, file digest or decoded reference excerpt repeated across the new panel and the 455 earlier adaptive recordings. We sorted the new panel by SHA-256 and marked it `audit`. Different productions of the same music could still overlap. No audio files from this panel are included.

The [37-recording evaluation panel](treble.txt) comes from the same pinned archive. We kept two seconds or more of instruments, music, short effects and synthesizers in mono or stereo at 44.1 kHz or above. The source pages linked to CC0 on 2026-12-31. We excluded ambiguous reuse, requests for credit and files with unverified metadata. The downloaded sizes and Git blob IDs matched the archive and the manifest pins SHA-256. A file named as WAV actually contained AAC and was excluded before evaluation. We checked the first audio stream of all 532 sources, including the earlier 495, for linear PCM or FLAC. No ID, archive uploader, source-page handle, digest or decoded reference excerpt repeats across the six adaptive manifests. The new panel is marked `audit` and has no role in fitting or checkpoint selection. Review original source declarations before reuse.

The [48-recording low-rate panel](narrow.txt) uses the same pinned CC0 collection. After checking the source pages, 50 candidates had distinct uploader handles. Stream checks excluded a Vorbis stream in a WAV file and a six-channel recording. The remaining 48 source hashes and decoded reference excerpts are distinct from the 532 preceding adaptive recordings. Each low-rate input comes from a mono or stereo reference at 44.1 kHz or above. No files entered fitting or model selection. See [paired results](../../docs/adaptive.md#low-rate-inputs) for a vocal failure that dominates the mean.

## Separate instrument check

The [instrument manifest](instruments.txt) uses Lawrence Fritts' [University of Iowa Musical Instrument Samples](https://theremin.music.uiowa.edu/MIS.html). The collection permits downloads and use in projects. We credit the source and link to the respective instrument page on each line. The repository contains no audio from this collection.

This panel exercises isolated pitches, sustained and plucked strings, brass, winds, piano, sharp percussion and decays. There are 69 different AIFF recordings across 35 pages including acoustic impulse playback. Repeated instruments, performers and recording setups mean that these 69 files are correlated. Report this check separately. It cannot stand in for finished music.

On each instrument page we sorted direct AIFF links by the SHA-256 of the decoded relative path. We considered the first ten eligible paths, excluding ambient silence and found objects. We kept up to two verified downloads per page within the same 26 MB bound. The balloon page had one sound. Eligibility requires at least two seconds of linear PCM, mono or stereo, at 44.1 kHz or above. 65 recordings were at 44.1 kHz and four at 96 kHz. Each ID is derived from the first 16 hexadecimal digits of the SHA-256. No clean excerpt repeated within this group or across the 532 earlier recordings. Only the external `audit` split accepts these paths.
