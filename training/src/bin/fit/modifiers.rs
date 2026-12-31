//! The CPU and Vulkan fitters use identical sample keys for data augmentation
//! and inverted dropout. Neither operation is present at inference.
use super::{BATCH, INPUT, OUTPUT, TARGETS, WIDTH};
use rayon::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    pub dropout: bool,
    pub augment: bool,
    pub weighted: bool,
}

fn mix(mut v: u32) -> u32 {
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    v ^ (v >> 16)
}

fn offset(step: usize) -> u32 {
    (step as u32).wrapping_mul(0x9e3779b9)
}

pub fn mask(values: &mut [f32], layer: usize, step: usize) {
    let base = offset(step).wrapping_add((layer * BATCH * WIDTH) as u32);
    values.par_chunks_mut(8192).enumerate().for_each(|(i, x)| {
        let base = base.wrapping_add((i * 8192) as u32);
        for (j, value) in x.iter_mut().enumerate() {
            *value = if mix(base.wrapping_add(j as u32)) < 858_993_459 {
                0.
            } else {
                *value * 1.25
            };
        }
    });
}

pub fn augment(x: &mut [f32], y: &mut [f32], step: usize) {
    x.par_chunks_exact_mut(INPUT)
        .zip(y.par_chunks_exact_mut(OUTPUT))
        .enumerate()
        .for_each(|(i, (x, y))| {
            let seed = offset(step).wrapping_add((i * 1024) as u32);
            let noise = |j| (mix(seed.wrapping_add(j)) >> 8) as f32 / 8388608. - 1.;
            let color = |band| 6. * noise(0) * band as f32 / 20. + 1.8 * noise(1 + band);
            for j in 0..110 {
                let tilt = color(j as u32 / 5);
                x[j] = (x[j] + (tilt + 1.8 * noise(32 + j as u32)) / 30.).clamp(-1.5, 1.5);
                x[j + 110] = (x[j + 110] + (tilt + noise(160 + j as u32)) / 30.).clamp(-1.5, 1.5);
            }
            for (j, target) in y.iter_mut().take(TARGETS).enumerate() {
                *target = (*target + color(8 + j as u32) / 24.).clamp(-2., 1.75);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_mask_on_forward_and_backward() {
        let mut x = vec![1.; 9321];
        mask(&mut x, 1, 61);
        let mut dx = vec![2.; x.len()];
        mask(&mut dx, 1, 61);
        assert!(x.iter().zip(dx).all(|(a, b)| 2. * a == b));
        assert!((1700..2100).contains(&x.iter().filter(|&&v| v == 0.).count()));
        let mut other = vec![1.; 9321];
        mask(&mut other, 0, 61);
        assert_ne!(other, x);
    }
}
