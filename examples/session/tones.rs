use std::f64::consts::TAU;

/// Confirm all tones survive on their intended channel. Fractional stream
/// offsets cancel in the magnitude of the complex tone projection.
pub fn check(raw: &[u8], web: bool, rate: usize) -> Result<(), String> {
    let frames = raw.as_chunks::<8>().0;
    if frames.len() != rate {
        return Err(format!("got {} of {rate} frames", frames.len()));
    }
    let amplitude = |hz: f64, channel: usize| {
        let mut r = 0.;
        let mut i = 0.;
        for (t, frame) in frames.iter().enumerate() {
            let offset = 4 * channel;
            let x = f32::from_le_bytes(frame[offset..offset + 4].try_into().unwrap()) as f64;
            let (s, c) = (TAU * hz * t as f64 / rate as f64).sin_cos();
            r += x * c;
            i += x * s;
        }
        r.hypot(i) * 2. / frames.len() as f64
    };
    let mut result = Ok(());
    for (hz, ch) in [(1511., 0), (2357., 1), (431., 0), (941., 1)] {
        if !web && hz < 1000. {
            continue;
        }
        let a = amplitude(hz, ch);
        let b = amplitude(hz, 1 - ch);
        println!(
            "  {hz:4} Hz  channel {}  amplitude {a:.6}  opposite {b:.6}",
            ch + 1
        );
        if !(a > 0.006 && a < 0.05 && b < a * 0.05) {
            result = Err(format!("missing or misplaced {hz} Hz tone"));
        } else if rate == 192000 {
            // First mirror pair of a 48 kHz source, relative to its own tone.
            let mirror = amplitude(48000. - hz, ch).max(amplitude(48000. + hz, ch));
            let dbc = 20. * (mirror / a).max(1e-10).log10();
            println!("    larger of 48 kHz +/- tone images {dbc:.2} dBc");
            if dbc > -60. {
                result = Err(format!("excess image energy for {hz} Hz tone"));
            }
        }
    }
    result
}
