//! Matched bandwidth loss for the listening room and the desktop demo.
//! The symmetric 97-tap FIR keeps both the frame count and the time origin.
//! This is an offline stimulus generator, outside the real-time filter.
pub fn limit_10k(samples: &[[f32; 2]]) -> Vec<[f32; 2]> {
    const HALF: usize = 48;
    let kernel: [f32; HALF + 1] = std::array::from_fn(|i| {
        if i == 0 {
            return 10_000. / 24_000.;
        }
        let t = std::f32::consts::PI * i as f32;
        let win = 0.5 + 0.5 * (t / HALF as f32).cos();
        win * (t * 10_000. / 24_000.).sin() / t
    });
    let dc = kernel[0] + 2. * kernel[1..].iter().sum::<f32>();
    let mut x = vec![[0.; 2]; samples.len() + 2 * HALF];
    x[HALF..][..samples.len()].copy_from_slice(samples);
    x.windows(2 * HALF + 1)
        .map(|span| {
            let mut y = span[HALF].map(|v| v * kernel[0]);
            for j in 1..=HALF {
                for c in 0..2 {
                    y[c] += (span[HALF - j][c] + span[HALF + j][c]) * kernel[j];
                }
            }
            y.map(|v| v / dc)
        })
        .collect()
}
