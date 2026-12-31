# Local AutoEq matching

The routing executable embeds a sorted index derived from [AutoEq's recommended HeSuVi results](https://github.com/jaakkopasanen/AutoEq/tree/master/results). See the [MIT notice](AutoEq-LICENSE.txt) or run `hifi-curve --autoeq-license`. No Python runtime, network lookup, persistent device ID or additional audio processing stage is needed.

On PipeWire output property changes, the controller compares the entire normalized node description with the index. Case, spaces and most punctuation are ignored. Plus signs are retained. Model-only aliases require a combination of letters and digits and at least six bytes. Ambiguous keys are omitted. The initial snapshot yielded 5,990 distinct labels, including measurement variants, and 8,486 lookup keys. A user-assigned or generic name may miss or misidentify a model. A DAC does not identify its analog headphones. Use a manual preset in those cases.

Only the default EQ paths (`eq` and `eq-air` without custom weights) use this lookup for correction. Each eligible sink gets its own five weights. Manual EQ wins, and unmatched outputs retain the original mild curve. Use Flat or turn off EQ to avoid correction. The attached filter publishes its match for inspection in `hifi-curve status --json` under `autoeq` and `autoeq_weights`.

The offline compiler centers each GraphicEQ response over 60–10,500 Hz, scales it to 50% and fits the measured small-signal response of the existing five filters at 48 kHz. Regularization, 0.25 dB steps and ±2 dB limits per weight keep the changes modest. Overlap can change the total response. This is an approximate starting point, without in-ear measurement, personal calibration or a guaranteed match to any target.

## Updates

[Dependabot](../.github/dependabot.yml) checks the AutoEq Git submodule weekly. The entry in [upstream](../upstream) is a revision pointer. Leave it uninitialized even when building from source. The application reads the embedded [index](autoeq.tsv), and the [lock file](autoeq.lock) identifies its source commit and both SHA-256 digests.

The [CI template](../.github/templates/autoeq.yml) is pending activation. Until it is installed as `.github/workflows/autoeq.yml`, run the refresh and tests below manually on each Dependabot update and include the data changes with the pin. Once enabled, CI previews a rebuild on pull requests with read-only repository permissions. Review the upstream changes before merging. Once the pin lands on main, CI rebuilds the table and runs tests before committing only the changed table and lock file. After a failed job, the last committed table remains usable. Retry with the AutoEq index workflow on main. A changed license, changed archive under the same revision, invalid archive layout or unexpected index size requires investigation.

The maintainer tool downloads only LICENSE and results/hesuvi.zip from the pinned upstream commit. No upstream code is run. The Git index supplies the pin, so stage a changed gitlink before testing it. To verify locally on Linux, install Git, curl, sha256sum and bsdtar alongside the normal build dependencies.

```sh
cargo run --release --locked --example autoeq -- --check
cargo build --release --locked --workspace --lib --bins --example session --features neural
target/release/examples/session --autoeq
```

To regenerate after an intentional change, run `cargo run --release --locked --example autoeq -- --refresh`, review `git diff -- data` and rerun the checks. The upstream license also ships in the router via `hifi-curve --autoeq-license`. Existing installations pick up new data on their next build and install.
