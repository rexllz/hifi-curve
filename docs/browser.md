# Listening room

[Listen in English](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en) · [简体中文](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh)

The listening room embeds the Rust engine in WebAssembly, the [CC0 stereo loop](../control/assets/README.md), styles, scripts and license notices. For an offline copy, [download the complete HTML file](https://raw.githubusercontent.com/rexllz/hifi-curve/gh-pages/listening-room.html) and open it in a current browser. The separately installed [desktop dashboard](controls.md) controls the real session.

## Try it in a minute

1. Turn off other processing, including the desktop filter, and start at a comfortable volume. The page itself never changes the system output or settings.
2. Press **A** twice and **B** twice. Each click restarts the selected passage. The initial A has a simulated 10 kHz cutoff. B applies Air 2 to that same version. **Play original** plays the intact excerpt. The waveform shows the reference throughout.
3. Choose **As recorded** to compare without artificial damage. Set **EQ → EQ + Air 2** to keep the same default five-band curve on both sides. There are also comparisons for EQ alone, both effects together and the older Classic estimator.
4. Select two players or an unknown source format. Air 2 now waits. Compare EQ with EQ + Air 2 to check that EQ stays on. Wireless mode simulates the lower synthesis ceiling and gain. This page cannot identify a real route or model a Bluetooth encoder.
5. Open a local mono or stereo file lasting at least half a second, up to 96 MiB. Browser codec support varies. Long files can need considerable memory because the browser decodes the entire file. The start slider selects up to 20 seconds.

All paths render stereo at 48 kHz. Mono samples are duplicated. The room compensates DSP delay and uses the same 97-tap low-pass kernel as the Linux demo. The desktop demo rounds samples to 16 bits before sending them to PipeWire. The room keeps floating-point samples. The browser or OS may resample before playback.

The LUFS and true-peak readings precede matching, volume and the short fades at playback boundaries. The default target is the quietest integrated level that leaves at least 1 dB of estimated peak headroom on all versions without boosting any of them. With matching off, the page applies only a common peak margin before the volume control. Silent clips can be too quiet to match. Activity is the share of short frames with added signal. It cannot measure quality.

## Compare Film with Air 2

[Listen to the two stages](https://rexllz.github.io/hifi-curve/listening-room.html?lang=en&compare=film) · [用同一段音频对比 Air 2 和 Film](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh&compare=film)

A is the regular 5 ms renderer. B uses that renderer followed by the optional [Film stage](../training/studies/context.md) at 90.33 ms total. Listen to the simulated cutoff, then choose **As recorded**. Try a short, familiar clip. Keep the same EQ on both sides with **EQ + Air 2 → EQ + Film**. Set **Direct → Film** to hear the total change against the input. A percentage describes how often B added a signal. The loudness, peak and processing delay are shown separately for A and B. Both outputs start at the same sample in the browser. There is no video-sync test here.

This page renders in small batches so that the browser can handle a new selection before processing finishes. An obsolete batch cannot replace the current one. Only the optional historical 65 ms lab still uses its original single-call research binary for the longer side.

## Blind comparison

The **six preference trials** answer which version you like better. The two buttons use numbers. Each sound appears on each side three times in a shuffled order. Play both, then pick 1, 2 or a tie. Only the final count reveals the names. The result describes your preference for this excerpt. Repeating the same sound does not give six independent listeners. A tie is a reasonable reason to stay with the lower delay.

Both tests require different audio and measurable loudness. They match the levels during the exercise and restore your previous setting afterward. Changing the input, route or pair cancels the run. All results last only in this page.

The 12-trial ABX exercise requires two different renders and measurable loudness. It locks matching and hides levels, activity, processing labels and the original button. A and B are fixed. X is chosen independently as A or B on each trial. Play all three before guessing. The score appears only at the end. Changing the file, excerpt, processing pair, input condition or route resets the run.

For one fixed, completed 12-trial test with independent fair guesses, 10 or more correct has probability 79/4096. Repeated attempts, practice, selective reporting and early stopping change that interpretation. Discrimination and preference answer different questions.

## Historical 65 ms research model

[Open the 65 ms listening lab](https://rexllz.github.io/hifi-curve/listening-lab.html?lang=en) · [长延时试听室](https://rexllz.github.io/hifi-curve/listening-lab.html?lang=zh)

The [downloadable lab](https://raw.githubusercontent.com/rexllz/hifi-curve/gh-pages/listening-lab.html) contains both compiled engines. Its initial comparison is desktop Air 2 versus a wider offline model with 60 ms of additional context. Both see the very same stereo clip. A uses the 5 ms estimator and B uses the 65 ms estimator. The lab compensates the two delays, including the end of the clip. It can also compare the input directly with the experiment. Try an intact passage as well as a filtered one. The percentage readout belongs to B. Switching the simulated route to two simultaneous players or an unknown format should give identical samples.

The two model sizes, features and weights differ as well as the delay. This is a comparison of two complete systems. It cannot isolate the benefit of buffering or predict a movie player's lip sync. The desktop installer omits the 65 ms experiment. See the [study design](../training/studies/README.md).

![Matched comparison of Air 2 and the 65 ms research model](listening-lab.png)

## Reproduce

```sh
rustup target add wasm32-unknown-unknown
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="--remap-path-prefix=$HOME=/builder" \
  cargo build --release --locked --lib --features neural --target wasm32-unknown-unknown
cargo run --locked --example listen -- target/wasm32-unknown-unknown/release/hifi_curve.wasm listening-room.html
cargo test --locked --all-features --lib preview::
```

The following optional steps add the earlier 65 ms research model to a separate lab. Start in the root of a full checkout after building the ordinary module above. The [study patch](../training/studies/temporal.patch) changes feature definitions. The [listening patch](../training/studies/listen.patch) supplies the experimental weights only to the 48 kHz preview engine. Use a separate source and build tree.

```sh
root=$PWD
lab=$(mktemp -d /var/tmp/listen.XXXXXXXX)
git archive cdec1e5 | tar -xf - -C "$lab"
(
  cd "$lab"
  git apply "$root/training/studies/temporal.patch"
  git apply "$root/training/studies/listen.patch"
  cp "$root/training/studies/horizon.f32le" .
  export AIR_STUDY=horizon
  export CARGO_TARGET_DIR="$lab/target"
  export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="--remap-path-prefix=$HOME=/builder --remap-path-prefix=$lab=/lab"
  cargo test --locked --all-features --lib preview::
  cargo build --release --locked --lib --features neural --target wasm32-unknown-unknown
)
cargo run --locked --example listen -- target/wasm32-unknown-unknown/release/hifi_curve.wasm \
  listening-lab.html "$lab/target/wasm32-unknown-unknown/release/hifi_curve.wasm"
```

Inspect the compiled module for local paths and remap additional build roots before distribution. Check desktop and phone widths. Verify a short mono file, a stereo clip exceeding 20 seconds, invalid media followed by demo reload, rapid replay, silence, ABX cancellation and a completed run. Check the direct and EQ fallback cases with the simulated route menu.

![Two listening buttons, waveform, activity and comparison controls](listening-room.png)
