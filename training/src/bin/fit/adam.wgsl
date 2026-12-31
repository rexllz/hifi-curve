@group(0) @binding(0) var<storage, read_write> w: array<f32>;
@group(0) @binding(1) var<storage, read> gradient: array<f32>;
@group(0) @binding(2) var<storage, read_write> first: array<f32>;
@group(0) @binding(3) var<storage, read_write> second: array<f32>;
@group(0) @binding(4) var<storage, read> settings: array<f32>;

@compute @workgroup_size(128)
fn main(@builtin(global_invocation_id) t: vec3u) {
    let j = t.x;
    if j >= arrayLength(&w) {
        return;
    }
    let g = clamp(gradient[j] * settings[1], -1., 1.);
    let m = first[j] * 0.9 + g * 0.1;
    let v = second[j] * 0.999 + g * g * 0.001;
    first[j] = m;
    second[j] = v;
    w[j] = w[j] * (1. - settings[3]) - settings[2] * m / (sqrt(v) + 1e-8);
}
