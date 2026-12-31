# Do the high-frequency numbers track listener scores?

[ODAQ v1](https://zenodo.org/records/10405774), from Fraunhofer IIS and Netflix, includes controlled listening tests of stereo music and movie material. We use it for evaluation only.

**No listener in this study rated Air 2 or Film.** We can ask whether people ranked the *supplied stimuli* in the same order as our errors against their references. We can separately measure how Hi-Fi Curve changes those errors. This experiment cannot tell us whether someone likes the sound of a new render.

## Method

Use all 17 listening panels whose underlying recordings are CC BY or CC0 according to the archive. Ten use music, including solos, and seven use film-like dialogue mixes. Two music panels test each of five impairments. The impairments are bandwidth restriction, changing tonal character, replacing tones with noise, missing spectral regions and energy smeared ahead of an attack. The dialogue panels test separation. Several panels share production material. Elephants Dream also appears in the [movie check](soundtracks.md).

Each panel contains a reference, two low-pass anchors at 3.5 and 7 kHz, and five processing conditions. We average the 26 published ratings for each stimulus. The [calculation](../src/bin/odaq.rs) uses 17 × 8 inputs. Every row in the [comparison table](../../docs/results/adaptive/odaq.csv) retains the **input** mean score. It occurs twice because we render two outputs.

For each panel, calculate the Spearman correlation between the mean listener scores and the negative of each input's error. Use midranks for ties. Average the correlations across panels with both rankings defined. A positive correlation means the metric tends to rank a higher-rated input closer to its reference. In addition to the full panel, calculate the same measure on just the five processing conditions. The reference and two deliberately poor anchors can make an ordering task easier. Even these five conditions can span a wide range of quality.

- The first two errors use the [existing normalized spectral magnitude metric](../../docs/adaptive.md#held-out-recordings). This measures the targeted part of the spectrum in isolation.
- A [third measurement](../src/bin/odaq/quality.rs) covers 40 Hz to 20 kHz. Use 18 half-octave bands, truncated at 20 kHz, in 2,048-frame Hann windows every 512 frames. For each channel sum power in each band, add a floor 70 dB below the reference's loudest frame in that range, then take the RMS difference between the two sets of dB levels. This is a simple distance with no fitted parameters or mapping to a listening scale.
- For both playback versions, decode the input once to stereo float PCM at 48 kHz. Use the same one-stream wired route as the rest of the study, no EQ, the streaming path, one drain and a common time origin. Retain alignment warnings. Keep reference signals away from the renderers.

## What the original listeners heard

The table gives mean rank correlations for the **supplied inputs**. All 17 panels had a defined ranking. Zero would indicate no rank correlation. A value of one would indicate the same ranking.

| Comparison | 12–20 kHz | 8–20 kHz | 40 Hz–20 kHz log bands |
| --- | ---: | ---: | ---: |
| All eight conditions, 17 panels | 0.553 | 0.674 | 0.791 |
| Five processed conditions only, 17 panels | 0.377 | 0.482 | 0.641 |
| All eight conditions, 10 music panels | 0.464 | 0.712 | 0.755 |
| Five processed conditions only, 10 music panels | 0.380 | 0.720 | 0.520 |

Seven input/reference pairs triggered an alignment warning (coarse lag greater than two samples in magnitude or correlation below 0.30). These were the Q4 condition in all seven dialogue mixes. We kept the full sample and repeated the calculation on the ten complete panels without warnings. This removes every dialogue mix, so the last two rows answer a different question. The order of the two broader measures changes. There are few observations in each ranking. The results do not support picking a universal predictor of listening quality.

## What the two renderers changed

Positive values mean a smaller error after processing. The first two differences are in percentage points (pp). The last difference measures a reduction in RMS log-band distance in dB. A change in any of these quantities can be inaudible.

| Condition | Edited | Mean 12–20 kHz | ≥1 pp better / worse | Mean 8–20 kHz | ≥1 pp better / worse | Log bands |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Low-pass anchors, Air 2 | 17/34 | +3.598 | 14 / 1 | +2.683 | 14 / 0 | +1.265 |
| Low-pass anchors, Film | 17/34 | +3.535 | 15 / 0 | +2.551 | 14 / 0 | +1.122 |
| Other processing, Air 2 | 41/85 | −0.796 | 3 / 4 | −0.073 | 3 / 2 | +0.088 |
| Other processing, Film | 40/85 | −0.624 | 5 / 3 | −0.057 | 4 / 2 | +0.073 |

Both renders left 13 of 17 clean references unchanged to the numerical floor. A violin excerpt exceeded the −60 dB edit threshold with both models (−56.31 and −57.58 dB of edit relative to input). Neither renderer introduced new sample overs. The 272 rows matched byte for byte in two renders with different thread counts.

**The cutoff matters.** The same jazz recording benefited in the high-band measurement at 9 and 10.5 kHz cutoffs. At the 12 kHz cutoff, 12–20 kHz error instead grew by 72.78 pp with Air 2 and 81.54 pp with Film. The guitar test also regressed at 12 kHz. Both have strong time alignment. The reference holds very little energy in the top band, making relative changes large. The broad log-band distance also got worse on these two inputs. This is a reason to keep an unprocessed comparison and to treat treble extension as optional.

A better average on intentionally low-pass inputs gives no guarantee for normally encoded music. No ODAQ material was used to fit or choose the two models, and these comparisons cannot establish preference for either one.
## Reproduce

The [Rust program](../src/bin/odaq.rs) works offline. To repeat the rank analysis from the saved comparison, use the [training build requirements](../README.md) and the repository root.

```sh
cargo build --release --locked --manifest-path training/Cargo.toml --bin odaq
bin=training/target/release/odaq
"$bin" report docs/results/adaptive/odaq.csv
```

For a new render, obtain ODAQ.zip from [record 10405774](https://zenodo.org/records/10405774) in a private working directory. Review the license details in the archive. The program verifies the 1,048,071,792-byte ZIP with SHA-256 `ef9004e2bce5876c6c8b1f44e211d9d9f9400fb736b17ddc7a649b40a50cd025` before reading members. Use system Info-ZIP `unzip` and FFmpeg. It reads the score table and the selected WAV members through pipes. It writes only the comparison table to standard output. Different FFmpeg versions can give small numerical differences.

```sh
RAYON_NUM_THREADS=4 "$bin" score /path/to/ODAQ.zip > /tmp/odaq-results.csv
"$bin" report /tmp/odaq-results.csv
```

## Credits

The `input_mean` values are aggregates calculated from ODAQ v1 listening results, © Fraunhofer Institute for Integrated Circuits IIS and Netflix, Inc., [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). We selected panels, averaged the ratings, and added measurements of our own. See [Torcoli, Wu, Dick, Williams, Halimeh, Wolcott and Habets, *ODAQ: Open Dataset of Audio Quality*, ICASSP 2024](https://arxiv.org/abs/2401.00197). ODAQ's `_license_disclaimer.txt` and `_detailed_license.csv` identify the underlying sources. The project redistributes no ODAQ audio or individual responses.

| Material used for measurements | Source credited by ODAQ | License |
| --- | --- | --- |
| Trumpet | [musicmangoldy](https://freesound.org/people/musicmangoldy/sounds/59820/) | CC BY 4.0 |
| Two violin recordings | [FreqMan, 42955](https://freesound.org/people/FreqMan/sounds/42955/) and [25481](https://freesound.org/people/FreqMan/sounds/25481/) | CC BY 4.0 |
| Choral | [klankbeeld](https://freesound.org/people/klankbeeld/sounds/263612/) | CC BY 4.0 |
| Guitar | [graham_makes](https://freesound.org/people/graham_makes/sounds/447527/) | CC BY 4.0 |
| Glockenspiel | [Anasas6](https://freesound.org/people/Anasas6/sounds/502882/) | [CC0](https://creativecommons.org/publicdomain/zero/1.0/) |
| Accordion | [eyenorth](https://freesound.org/people/eyenorth/sounds/482213/) | CC BY 4.0 |
| Jazz | [scottdhampton](https://soundcloud.com/scottdhampton/byrd-in-hand-extended) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Castanets | [Satoration](https://freesound.org/people/Satoration/sounds/57299/) | CC BY 4.0 |
| Clapping | [guyburns](https://freesound.org/people/guyburns/sounds/485937/) | CC0 |
| Seven dialogue mixes | Fraunhofer IIS mixes using material from Cosmos Laundromat, Elephants Dream, Meridian and Sita Sings the Blues. See the credited source and background tracks for each mix in ODAQ. | CC BY 4.0 for the mixes |
