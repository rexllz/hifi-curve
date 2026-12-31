// The final batch is padded. Zero gradients make padding invisible.
@group(0) @binding(0) var<storage, read> output: array<f32>;
@group(0) @binding(1) var<storage, read> expected: array<f32>;
@group(0) @binding(2) var<storage, read_write> delta: array<f32>;
@group(0) @binding(3) var<storage, read> settings: array<f32>;
const BANDS: u32 = $BANDS;

@compute @workgroup_size(128)
fn main(@builtin(global_invocation_id) t: vec3u) {
    let row = t.x / BANDS;
    let i = row * (2u * BANDS) + t.x % BANDS;
    let j = i + BANDS;
    if row >= u32(settings[0]) {
        delta[i] = 0.;
        delta[j] = 0.;
        return;
    }
    let need = expected[j];
    let p = 1. / (1. + exp(-clamp(output[j], -24., 24.)));
    delta[i] = clamp(output[i] - expected[i], -0.25, 0.25) * (1. + 1.5 * need);
    if $WEIGHTED {
        delta[i] *= 1. + 0.75 * need * clamp(expected[i], -1., 1.);
    }
    delta[j] = 0.18 * (p - need);
}
