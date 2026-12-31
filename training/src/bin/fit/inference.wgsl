// One input vector, eight output neurons per group. Reduce sixteen
// partial dot products per neuron instead of padding a full train batch.
const K: u32 = $K;
const N: u32 = $N;
const HIDDEN: bool = $HIDDEN;
@group(0) @binding(0) var<storage, read> input: array<f32>;
@group(0) @binding(1) var<storage, read> w: array<f32>;
@group(0) @binding(2) var<storage, read_write> output: array<f32>;
var<workgroup> partial: array<f32,128>;

@compute @workgroup_size(8,16)
fn main(@builtin(global_invocation_id) t:vec3u, @builtin(local_invocation_index) idx:u32) {
    var sum = 0.;
    for (var k = t.y; k < K; k += 16u) {
        sum = fma(input[k], w[k*N+t.x], sum);
    }
    partial[idx] = sum;
    workgroupBarrier();
    for (var offset = 64u; offset >= 8u; offset >>= 1u) {
        if idx < offset { partial[idx] += partial[idx+offset]; }
        workgroupBarrier();
    }
    if t.y == 0u {
        let value = partial[idx] + w[K*N+t.x];
        output[t.x] = select(value,max(value, value*0.05),HIDDEN);
    }
}
