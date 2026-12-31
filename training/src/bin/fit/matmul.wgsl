// Each 16 x 16 workgroup computes a 64 x 64 tile. Hold four rows
// and four columns per invocation. Pad the inner stride of shared
// storage so loading transposed tiles does not serialize a whole bank.
// Rust substitutes compile-time dimensions and a short output expression.
const M: u32 = $M;
const N: u32 = $N;
const K: u32 = $K;
const TA: bool = $TA;
const TB: bool = $TB;

@group(0) @binding(0) var<storage, read> a: array<f32>;
@group(0) @binding(1) var<storage, read> b: array<f32>;
@group(0) @binding(2) var<storage, read_write> y: array<f32>;
@group(0) @binding(3) var<storage, read> activation: array<f32>;
var<workgroup> left: array<f32, 1040>;
var<workgroup> right: array<f32, 1040>;

fn store(row: u32, col: u32, sum: f32) {
    if row < M && col < N {
        let index = row * N + col;
        $STORE
    }
}

@compute @workgroup_size(16, 16)
fn main(@builtin(local_invocation_id) t: vec3u, @builtin(workgroup_id) group: vec3u) {
    let x = group.x * 64u;
    let y0 = group.y * 64u;
    let i = t.y * 16u + t.x;
    var s0 = vec4f(0.);
    var s1 = vec4f(0.);
    var s2 = vec4f(0.);
    var s3 = vec4f(0.);
    for (var k = 0u; k < K; k += 16u) {
        for (var j = i; j < 1024u; j += 256u) {
            // In the weight gradient, A has an implicit final column of ones.
            let ai = select(j / 16u, j % 64u, TA);
            let ak = select(j % 16u, j / 64u, TA);
            let row = ai + y0;
            var av = 0.;
            if row < M && ak + k < K {
                if TA {
                    if row == M - 1u {
                        av = 1.;
                    } else {
                        av = a[(k + ak) * (M - 1u) + row];
                    }
                } else {
                    av = a[row * K + k + ak];
                }
            }
            left[ak * 65u + ai] = av;
            let bi = select(j % 64u, j / 16u, TB);
            let bk = select(j / 64u, j % 16u, TB);
            let col = bi + x;
            var bv = 0.;
            if col < N && bk + k < K {
                if TB {
                    bv = b[col * K + k + bk];
                } else {
                    bv = b[(k + bk) * N + col];
                }
            }
            right[bk * 65u + bi] = bv;
        }
        workgroupBarrier();
        for (var d = 0u; d < 16u; d += 1u) {
            let r = d * 65u + t.y;
            let c = d * 65u + t.x;
            let rhs = vec4f(right[c], right[c+16u], right[c+32u], right[c+48u]);
            s0 = fma(vec4f(left[r]), rhs, s0);
            s1 = fma(vec4f(left[r+16u]), rhs, s1);
            s2 = fma(vec4f(left[r+32u]), rhs, s2);
            s3 = fma(vec4f(left[r+48u]), rhs, s3);
        }
        workgroupBarrier();
    }
    for (var j = 0u; j < 4u; j += 1u) {
        let col = x + t.x + 16u * j;
        let row = y0 + t.y;
        store(row, col, s0[j]);
        store(row + 16u, col, s1[j]);
        store(row + 32u, col, s2[j]);
        store(row + 48u, col, s3[j]);
    }
}
