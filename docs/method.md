# Listening and evaluation protocol

This is a small engineering audit. A closer spectral match, lower error or higher rate cannot demonstrate a listening preference. There are no human ratings. Results apply to this collection and the specified implementations.

## Original 0.1 evaluation panel

The [0.2 validation report](validation.md) describes the new holdout. The original panel below now serves as regression data.

The 32 files in [unseen.txt](../model/unseen.txt) are a deterministic new panel from the pinned [SoundSafari CC0 repository](https://github.com/SoundSafari/CC0-1.0-Music/tree/655388f987eacf6d08d73080fcc3e727f267bfde). The panel was fixed before evaluating this DSP version. No audio from this evaluation panel is redistributed. File selection used these rules.

1. Select WAV paths under freesound.org of 4,500,000 to 9,000,000 bytes with simple alphanumeric filenames, dots, dashes and underscores. Sort by ascending Git blob ID.
2. Exclude uploader handles from the 25 training, development and old test files and the 32 earlier listening-study files, including the material used to derive the five-band preference. Exclude deleted-user placeholders. Take one file per remaining uploader until 32 are selected. Handles are imperfect proxies for artist identity.
3. Check the Git object ID and record a SHA-256 digest. Use at most the first 25 seconds decoded as stereo, 48 kHz float. No channel screening or listening-based exclusion. Encode an additional pair with FFmpeg AAC-LC and Opus, each at 96 kb/s. No alignment search. Compare the common prefix of decoded and original streams.
4. Count files equally. Give the mean as well as the number improving or regressing. Do not select parameters on this panel. Subsequent tuning on these examples would make them development data.

## Tone

Measure the centered log energies of the stereo sum of squared bandpass outputs at the five specified centers, Q 1.4. Trim test inputs down to a maximum sample of 0.25 where necessary so peak protection does not drive the comparisons. The fixed baseline uses Game and the adaptive path uses Balanced. Centering the log energies removes the effect of their different constant trims. All front-end delays are compensated. Use two separate questions.

* Does the adaptive stage move the unaltered track closer to the fixed five-band preference than the same base curve alone? Use root mean square distance in dB. This is a directional measure.
* With an artificial 3 dB cut or boost at 2.3 kHz, Q 1.15, does it move closer to the original recording with the base curve applied? Include both signs to avoid favoring a fixed presence boost. Also report how far the unaltered recording moves. This is a recovery measure.

## Optional high band

Compare the Air synthesis stage with itself at identical 22% mix, with and without the source gate. No tone or peak stage in this comparison. Evaluate on unaltered, AAC and Opus input. The gate uses the existing analysis spectrum, soft spectral-edge evidence, and donor energy spread. No reference audio is used by the processor.

For each active clean 5 ms window on a 2.5 ms hop, compute the mean absolute error of 12–20 kHz relative energies versus the unencoded track. Each band spans 1 kHz. Reference windows below the training floor are excluded. Report the mean by file across eight bands and active windows. Also report the residual level relative to input by file. Count a change above −60 dB as active for descriptive coverage only. This estimator shares features with the training loss. It does not score transients, spatial fidelity or the plausibility of synthesized partials. Clean-input error should be near zero. Treat any output change on clean material as a cost.

## Routing and latency

Use a private PipeWire server, WirePlumber policy profile with no device monitors, and a null output. First start actual SDL streams and optionally a fresh headless Firefox with Web Audio, then insert the filter live. Manually tap the final null device ports to verify frequencies and left/right separation. A monitor selected by name can be redirected to the smart filter input.

For timing, split a deterministic stereo probe into a direct reference and a measured path. Record both in one four-channel stream, first through the unfiltered null output, then with each filter. For a given rate and quantum subtract the unfiltered lag. Compare the full one-second active signal to the aligned Rust output. The dry error limit is −95 dB and the filtered limit is −65 dB, normalized by the corresponding reference energy. The floor displayed is −150 dB. PipeWire can begin an analysis period at different offsets in the leading silence. No physical output, microphone, real game title, Bluetooth transport, USB clock or acoustic latency is tested by this fixture.

## Linear control and stress conditions

The [predictor comparison](../examples/predictors.rs) fits eight affine regressors with an intercept and the same 46 features as Air. It uses the 521,014 training examples, including clean, AAC 64, 96 and 160 kb/s conditions. It minimizes mean squared prediction error per output plus 0.00001 times the squared norm of the slope vector. Biases are unpenalized. Training the linear control has no effect on the released weights. Both predictors drive the same analysis, gate, donor choices, overlap, and 22% mix. The comparison includes a test that the offline neural render matches the production streaming output through a partial final hop.

The [comparison table](results/predictors.csv) has one row per file and condition. The two stages measure different errors in dB.

* `target_values` counts active time-band values where both sources meet the training floor. `zero_mae`, `linear_mae` and `model_mae` score the clipped training targets before rendering. The target correction is bounded to −20 through +60 dB. Weight these errors by `target_values` to compare a population of windows from the same four conditions as training.
* `spectral_values` counts values where the reference meets the floor. `dry_error`, `linear_error` and `air_error` score the actual upper-band envelope after rendering, without clipping the desired correction. Average the errors equally by recording within each condition. A good correction prediction can still make a poor output if the residual introduces inappropriate energy or the gate blocks a useful change.

The additional audit cases include MP3 at 96 kb/s, three Opus bitrates and a second encode of decoded AAC 96 kb/s to Opus 96 kb/s. For `mix`, average each decoded AAC 96 kb/s recording with the next intact recording in manifest order, wrapping once and cutting to the shorter length. The reference averages the corresponding two unencoded recordings. No loudness normalization is used. This tests masking by another simultaneous signal. It does not model a specific game's mixer. Each recording appears twice in this condition.

The predictor comparison is a follow-up analysis on the frozen audit set. The same underlying recordings occur in multiple conditions. Treat the 32 examples as a small exploratory panel. The repeated encodes and overlapping windows are correlated, and the split distributions differ. A train-to-audit gap can reflect both overfitting and distribution shift.
