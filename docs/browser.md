# Offline listening room

The same Rust engine builds to WebAssembly. A single generated HTML file contains the module, inline styles and scripts, license notices and optional sample data. The page has no CDN or network dependencies. External research links are ordinary links.

```sh
rustup target add wasm32-unknown-unknown
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="--remap-path-prefix=$HOME=/builder" \
  cargo build --release --locked --lib --features neural --target wasm32-unknown-unknown
cargo run --locked --example listen -- target/wasm32-unknown-unknown/release/hifi_curve.wasm listening-room.html
```

For distribution, inspect the compiled module for local paths and remap any additional build roots.

Open the resulting page in a modern browser. Choose a local mono or stereo file of at least half a second. The browser must support the format. It decodes the file locally and renders up to 20 seconds at a time at 48 kHz. Long files require enough memory for a full browser decode. The optional third argument to the packaging tool is reserved for the credited [BaDoink CC0 demo](https://freesound.org/people/BaDoink/sounds/566507/) if you have prepared that specific six-second AAC-decoded excerpt.

Turn off other equalizers and the system filter to avoid processing the preview twice. Keep the listening volume comfortable. By default the five clips are delay-aligned and attenuated to a shared integrated loudness while leaving peak margin. Switching preserves playback position. The graph shows the final linear EQ state of the excerpt. Air synthesis and peak protection cannot be summarized by this graph.

For a discrimination check, select Balanced and start ABX to compare it to Reference. Select Air to compare it to Balanced. X is chosen independently as A or B on each of 12 trials. Matching is locked and the graph is hidden. Listen to all three samples, then choose X = A or X = B. Switching the source or excerpt resets the test. For one fixed, completed 12-trial test with independent fair guesses, 10 or more correct has probability 79/4096. Repeated attempts, practice, selective reporting and early stopping change that interpretation. Discrimination and preference answer different questions.

The Linux route selector is an illustration. Copying a command or playing a clip does not run a terminal command, change the system profile or verify a physical DAC rate.
