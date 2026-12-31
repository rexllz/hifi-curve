# Evaluation audio and credits

## Film soundtracks

Use the complete stereo FLAC files in [Xiph's test media collection](https://media.xiph.org/video/derf/). All three are 48 kHz stereo. The [evaluator](src/bin/soundtracks.rs) checks SHA-256 and decoded frame counts. No soundtrack audio or encoded copies are distributed in this project.

| ID | Reference | Length | Source and credit |
| --- | --- | ---: | --- |
| ed | [ED-CM-St-16bit.flac](https://media.xiph.org/video/derf/flac/ED/ED-CM-St-16bit.flac) | 658.32 s | Elephants Dream, © 2006 Blender Foundation / Netherlands Media Art Institute / [elephantsdream.org](https://orange.blender.org/blog/creative-commons-license/), CC BY 2.5 |
| bbb | [BigBuckBunny-stereo.flac](https://media.xiph.org/video/derf/flac/BBB/BigBuckBunny-stereo.flac) | 596.46 s | Big Buck Bunny, © 2008 Blender Foundation / [bigbuckbunny.org](https://peach.blender.org/about/), CC BY 3.0 |
| sintel | [sintel_trailer-audio.flac](https://media.xiph.org/video/derf/flac/Sintel/sintel_trailer-audio.flac) | 52 s | Sintel trailer, © Blender Foundation / [sintel.org](https://durian.blender.org/sharing/), CC BY 3.0 |

The files are the references for new encoding passes. A FLAC container alone cannot establish what happened during production or how much treble the creators intended. The mixes contain different combinations of music, speech and effects. The measurements do not isolate dialogue, listener preference, intelligibility or video synchronization.

Build in the offline training workspace. Supply the three files listed above in a local directory. The second argument must be a new directory under an existing parent. The tool makes temporary encodes there and removes its own encodes after decoding. No network is used. FFmpeg needs libmp3lame, AAC, libopus and FLAC. The reference run uses FFmpeg n9.1. Other builds can produce different signals. Limit concurrency for smaller machines.

```sh
cd training
cargo test --locked --release --bin soundtracks
cargo build --locked --release --bin soundtracks
RAYON_NUM_THREADS=3 target/release/soundtracks /path/to/mixes target/movie-encodes > target/soundtracks.csv
```

See the [numerical results](../docs/results/adaptive/soundtracks.csv) and [interpretation](../docs/adaptive.md#film).

## Listening scores

[ODAQ v1](https://zenodo.org/records/10405774), from Fraunhofer IIS and Netflix, includes controlled listening tests of stereo music and movie material. We use it for evaluation only.

**No listener in this study rated Air 2 or Film.** We can ask whether people ranked the *supplied stimuli* in the same order as our errors against their references. We can separately measure how Hi-Fi Curve changes those errors. This experiment cannot tell us whether someone likes the sound of a new render.

The [Rust program](src/bin/odaq.rs) works offline. To repeat the rank analysis from the saved comparison, use the [training build requirements](README.md) and the repository root.

```sh
cargo build --release --locked --manifest-path training/Cargo.toml --bin odaq
bin=training/target/release/odaq
"$bin" report docs/results/adaptive/odaq.csv
```

For a new render, obtain ODAQ.zip from [record 10405774](https://zenodo.org/records/10405774) in a private working directory. Review the license details in the archive. The program verifies the 1,048,071,792-byte ZIP with SHA-256 `ef9004e2bce5876c6c8b1f44e211d9d9f9400fb736b17ddc7a649b40a50cd025` before reading members. Use system Info-ZIP `unzip` and FFmpeg. It reads the score table and the selected WAV members through pipes. It writes only the comparison table to standard output. Different FFmpeg versions can give small numerical differences.

```sh
RAYON_NUM_THREADS=4 "$bin" score /path/to/ODAQ.zip > training/target/odaq-results.csv
"$bin" report training/target/odaq-results.csv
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
