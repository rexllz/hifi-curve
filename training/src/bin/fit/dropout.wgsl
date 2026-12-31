// Inverted dropout during fitting only. Hash the update and neuron index
// for a reproducible mask independent of dispatch and workgroup order.
@group(0) @binding(0) var<storage, read_write> values: array<f32>;
@group(0) @binding(1) var<storage, read> settings: array<f32>;

@compute @workgroup_size(128)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&values) { return; }
    var a = id.x + u32(settings[4]) * 0x9e3779b9u + $SALT;
    a = (a ^ (a >> 16u)) * 0x7feb352du;
    a = (a ^ (a >> 15u)) * 0x846ca68bu;
    a ^= a >> 16u;
    values[id.x] = select(values[id.x] * 1.25, 0., a < 858993459u);
}
