//! Half-bin carriers span donor bands with a sharp edge just under 14 kHz.
//! Leave room for a native ultrasonic pilot and the synthesized correction.
pub fn carriers(i: usize, rate: usize) -> f32 {
    let t = std::f64::consts::TAU * i as f64 / rate as f64;
    [
        6500., 7500., 8500., 9500., 10500., 11500., 13100., 13500., 13900.,
    ]
    .iter()
    .map(|f| (t * f).sin())
    .sum::<f64>() as f32
}
