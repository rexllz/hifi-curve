# Local AutoEq matching

The routing executable embeds a sorted index derived from [AutoEq's recommended HeSuVi results](https://github.com/jaakkopasanen/AutoEq/blob/7ae0f56d53074872b028649617a22bbb4232feb7/results/hesuvi.zip). See the [MIT notice](AutoEq-LICENSE.txt) or run `hifi-curve --autoeq-license`. No Python runtime, network lookup, persistent device ID or additional audio processing stage is needed.

On PipeWire output property changes, the controller compares the entire normalized node description with the index. Case, spaces and most punctuation are ignored. Plus signs are retained. Model-only aliases require a combination of letters and digits and at least six bytes. Ambiguous keys are omitted. 6,033 source results yield 5,990 distinct labels, including measurement variants, and 8,486 lookup keys. A user-assigned or generic name may miss or misidentify a model. A DAC does not identify its analog headphones. Use a manual preset in those cases.

Only the default EQ paths (`eq` and `eq-air` without custom weights) use this lookup for correction. Each eligible sink gets its own five weights. Manual EQ wins, and unmatched outputs retain the original mild curve. Use Flat or turn off EQ to avoid correction. The attached filter publishes its match for inspection in `hifi-curve status --json` under `autoeq` and `autoeq_weights`.

The offline compiler centers each GraphicEQ response over 60–10,500 Hz, scales it to 50% and fits the measured small-signal response of the existing five filters at 48 kHz. Regularization, 0.25 dB steps and ±2 dB limits per weight keep the changes modest. Overlap can change the total response. This is an approximate starting point, without in-ear measurement, personal calibration or a guaranteed match to any target.

## Reproduce locally

From the repository root with bsdtar installed, use a fresh temporary directory.

```sh
set -e
work=$(mktemp -d)
curl -fL https://raw.githubusercontent.com/jaakkopasanen/AutoEq/7ae0f56d53074872b028649617a22bbb4232feb7/results/hesuvi.zip -o "$work/eq.zip"
echo "96cc6df6cad65523c120cfd263f2c42a32eeb8a14a82dbfda25f23699c50c00b  $work/eq.zip" | sha256sum -c -
bsdtar -xf "$work/eq.zip" -C "$work"
cargo run --release --locked --features neural --example autoeq -- "$work/eq" > "$work/table"
cmp "$work/table" data/autoeq.tsv
cargo build --release --locked --workspace --lib --bins --example session --features neural
target/release/examples/session --autoeq
```
