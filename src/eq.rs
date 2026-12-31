//! Shared wire format for the five fixed EQ weights. Validate before switching.
pub const ARG: &str = "--eq=";
/// Center frequency, reference gain and pole Q shared by the DSP and the
/// interactive chart. Manual settings replace only the gains.
pub const CENTERS: [f64; 5] = [130., 350., 2300., 5000., 10000.];
pub const BASE_DB: [f64; 5] = [0.5, -0.75, 1.0, 0., 0.5];
pub const Q: [f64; 5] = [0.75, 0.9, 1.15, 1.5, 0.85];

pub fn parse(text: &str) -> Result<[f64; 5], &'static str> {
    const ERROR: &str = "Expected five comma-separated EQ values from -4 to +4 dB";
    let mut parts = text.split(',');
    let mut gains = [0.; 5];
    for gain in &mut gains {
        *gain = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| (-4.0..=4.0).contains(v))
            .ok_or(ERROR)?;
    }
    if parts.next().is_some() {
        return Err(ERROR);
    }
    Ok(gains)
}

#[cfg(test)]
mod tests {
    #[test]
    fn require_five_bounded_finite_weights() {
        assert_eq!(
            super::parse("0,-4,4,1.5,0").unwrap(),
            [0., -4., 4., 1.5, 0.]
        );
        for bad in [
            "1,2",
            "1,2,3,4,0,0",
            "NaN,0,0,0,0",
            "0,0,0,0,4.1",
            "0,0,0,0,-inf",
        ] {
            assert!(super::parse(bad).is_err());
        }
    }
}
