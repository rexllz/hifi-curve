# Air 2 on continuous film soundtracks

This is an external check of regular Air 2 and the optional Film second stage from [839e0a2](https://github.com/rexllz/hifi-curve/tree/839e0a2). They are fixed before measurement. The three mixes are reserved for reporting. Never fit, tune or select a model from these results. Neither a film nor a set of correlated windows is a listening panel.

## Reference audio

Use the complete stereo FLAC files in [Xiph's test media collection](https://media.xiph.org/video/derf/). All three are 48 kHz stereo. The [evaluator](../src/bin/soundtracks.rs) checks SHA-256 and decoded frame counts. No soundtrack audio or encoded copies are distributed in this project.

| ID | Reference | Length | Source and credit |
| --- | --- | ---: | --- |
| ed | [ED-CM-St-16bit.flac](https://media.xiph.org/video/derf/flac/ED/ED-CM-St-16bit.flac) | 658.32 s | Elephants Dream, © 2006 Blender Foundation / Netherlands Media Art Institute / [elephantsdream.org](https://orange.blender.org/blog/creative-commons-license/), CC BY 2.5 |
| bbb | [BigBuckBunny-stereo.flac](https://media.xiph.org/video/derf/flac/BBB/BigBuckBunny-stereo.flac) | 596.46 s | Big Buck Bunny, © 2008 Blender Foundation / [bigbuckbunny.org](https://peach.blender.org/about/), CC BY 3.0 |
| sintel | [sintel_trailer-audio.flac](https://media.xiph.org/video/derf/flac/Sintel/sintel_trailer-audio.flac) | 52 s | Sintel trailer, © Blender Foundation / [sintel.org](https://durian.blender.org/sharing/), CC BY 3.0 |

The files are the references for new encoding passes. A FLAC container alone cannot establish what happened during production or how much treble the creators intended. The mixes contain different combinations of music, speech and effects. The measurements do not isolate dialogue, listener preference, intelligibility or video synchronization.

## Protocol

- Keep the clean reference as a control. Encode each complete mix once to MP3 at 64 kb/s, AAC at 64, 96 and 160 kb/s and Opus at 48, 64, 96 and 128 kb/s. Use a seekable local file and decode back to two 48 kHz channels. Log the common length, alignment and correlation. Preserve any questionable matches in the table.
- Use one verified stereo stream, no EQ, no wireless limit and no final frame guard. Match each renderer's streaming delay. Keep detector state throughout the soundtrack and drain once, even when scoring shorter sections.
- Use the same [magnitude error and edit measurements](../src/metric.rs) as the [recording tests](../../docs/adaptive.md#held-out-recordings). Report full-mix results at 12–20 and 8–20 kHz. For each track, average its eight encoded results equally. Report each film separately so that a short trailer cannot obscure a longer film. Compare to decoded audio, then compare Film to Air 2 on the same input. A positive change in percentage points (pp) means lower error.
- Also inspect non-overlapping 20 s sections, including the remainder. A tail shorter than one second joins the preceding section. Keep sections below −55 dB of reference energy at 12–20 kHz for a separate check of edit level, since dividing by a near-empty band can inflate errors. Count changes of at least one point in each direction. Inspect the worst section, clean edits and new sample overs. Do not treat adjacent sections or encodes as independent recordings.

## Reproduce

Build in the offline training workspace. Supply the three files listed above in a local directory. The second argument must be a new directory under an existing parent. The tool makes temporary encodes there and removes its own encodes after decoding. No network is used. FFmpeg needs libmp3lame, AAC, libopus and FLAC. The reference run uses FFmpeg n9.1. Other builds can produce different signals. Limit concurrency for smaller machines.

```sh
cd training
cargo test --locked --release --bin soundtracks
cargo build --locked --release --bin soundtracks
RAYON_NUM_THREADS=3 target/release/soundtracks /path/to/mixes target/movie-encodes > target/soundtracks.csv
```

## Results

The [protocol and models](https://github.com/rexllz/hifi-curve/tree/3d91c2a/training/studies/soundtracks.md) were fixed before these [1,242 rows](../../docs/results/adaptive/soundtracks.csv) were measured. Each mix contributed nine versions including the control. Each version has one whole-track result and one result per section for each renderer.

Mean reduction in normalized spectral magnitude error relative to the unprocessed decode across the eight encodes of each full mix, in pp.

| Stereo mix | Air 2, 12–20 kHz | Film, 12–20 kHz | Extra from Film | Air 2, 8–20 kHz | Film, 8–20 kHz |
| --- | ---: | ---: | ---: | ---: | ---: |
| Elephants Dream | 2.292 | 2.311 | +0.019 | 0.575 | 0.580 |
| Big Buck Bunny | 2.029 | 1.937 | −0.092 | 0.955 | 0.914 |
| Sintel trailer | 3.178 | 3.087 | −0.091 | 0.801 | 0.780 |

**Use regular Air 2 first, including for movies.** Both renderers beat the input by at least 1 pp at 12–20 kHz on all nine MP3 64, AAC 64 and AAC 96 full mixes. No other full mix improved or worsened by 1 pp. The Opus results changed by less than 0.001 pp at all four bitrates on these three soundtracks. A small change is expected where decoded audio has no clear upper cutoff. Other encoders and mixes may behave differently.

At 12–20 kHz the extra 85.33 ms of buffering gave Film a slight advantage on one mix and a slight disadvantage on two. The equally weighted mean across the 24 encodes was 2.500 pp for Air 2 and 2.445 pp for Film. The median paired difference rounded to 0.00 pp. This small check did not reproduce the mean advantage of Film on the [separate recording panel](context.md#outcome-on-the-40-new-recordings). A larger estimate on a different set is compatible with a smaller result here.

All 66 sections passed the reference-energy screen. Of 528 encoded sections, both systems improved 193 by at least 1 pp at 12–20 kHz and worsened none by that much against the decode. Comparing Film with Air 2 directly, 4 improved by at least 1 pp, 518 changed less, and 6 worsened by at least 1 pp. The largest extra loss was 2.62 pp at 5:40 in Big Buck Bunny encoded as MP3 at 64 kb/s. The largest relative edit on the 66 unencoded control sections was −90.33 dB for Air 2 and −89.04 dB for Film. There were zero new sample overs. All time-origin checks returned zero lag and the lowest correlation was 0.9457.

A second pass with five workers instead of three matched every CSV byte on the same machine. The SHA-256 digest of the complete CSV was `b8f6e48cd531d622e4413259e00276fad406a7694239b0a98f24d45a67a0bbdd`.
