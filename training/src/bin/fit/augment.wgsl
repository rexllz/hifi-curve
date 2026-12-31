// Random spectral colour per training row. Apply the same 1 kHz tilt to
// current power, trailing power and the clean target. Small input jitter
// makes the estimator less sensitive to exact FFT-bin levels and floors.
@group(0) @binding(0) var<storage, read_write> x: array<f32>;
@group(0) @binding(1) var<storage, read_write> y: array<f32>;
@group(0) @binding(2) var<storage, read> settings: array<f32>;
fn noise(key: u32) -> f32 {
    var a = key;
    a = (a ^ (a >> 16u)) * 0x7feb352du;
    a = (a ^ (a >> 15u)) * 0x846ca68bu;
    a ^= a >> 16u;
    return f32(a >> 8u) * (1./8388608.) - 1.;
}
fn color(seed:u32, band:u32) -> f32 {
    let slope = 6. * noise(seed) * f32(band) / 20.;
    return slope + noise(seed+1u+band)*1.8;
}
@compute @workgroup_size(128)
fn main(@builtin(workgroup_id) g:vec3u,@builtin(local_invocation_id) l:vec3u) {
    let i=g.x;
    let j=l.x;
    if i>=u32(settings[0]) {return;}
    let seed=i*1024u + u32(settings[4])*0x9e3779b9u;
    if j<110u {
        let start=i*256u+j;
        let tilt=color(seed,j/5u);
        x[start]=clamp(x[start]+(tilt+1.8*noise(seed+32u+j))/30.,-1.5,1.5);
        x[start+110u]=clamp(x[start+110u]+(tilt+noise(seed+160u+j))/30.,-1.5,1.5);
    }
    if j<12u {
        let index=i*24u+j;
        y[index]=clamp(y[index]+color(seed,8u+j)/24.,-2.,1.75);
    }
}
