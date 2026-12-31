//! One set of listening preferences for all controls. Default restores the DSP curve.
pub const PRESETS: [(&str, &str); 9] = [
    ("Default", "default"),
    ("Flat", "0,0,0,0,0"),
    ("Warm", "1.5,0.75,0,-0.5,-0.5"),
    ("Bass boost", "2.5,0.5,0,0,0"),
    ("Vocal", "-0.5,-0.5,1.5,0.5,0"),
    ("Soft treble", "0,0,0,-1.5,-1.25"),
    ("V-shape", "2,-0.5,-0.5,0.5,1.5"),
    ("Open-ear", "1.5,0.5,0,-0.5,0"),
    ("Dialogue", "-1,-0.75,2,0.5,-0.5"),
];

pub fn index(curve: Option<&str>) -> Option<usize> {
    let Some(curve) = curve else { return Some(0) };
    let gains = super::eq::parse(curve).ok()?;
    PRESETS
        .iter()
        .position(|(_, v)| super::eq::parse(v) == Ok(gains))
}

pub fn describe(device: Option<&str>, curve: Option<&str>) -> (&'static str, String) {
    if let Some(device) = device {
        return ("AutoEQ", format!("AutoEQ · {device}"));
    }
    let name = index(curve).map_or("Custom", |i| PRESETS[i].0);
    (
        name,
        match name {
            "Default" => "Default · gentle curve".into(),
            "Flat" => "Flat · all bands at 0 dB".into(),
            _ => name.into(),
        },
    )
}

pub fn step(current: Option<usize>, forward: bool) -> &'static str {
    let n = PRESETS.len();
    let next = match (current, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
    };
    PRESETS[next].1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_default_manual_and_matched_curves() {
        assert_eq!(describe(None, None).1, "Default · gentle curve");
        assert_eq!(describe(None, Some("0,0,0,0,-0")).0, "Flat");
        assert_eq!(describe(None, Some("1.375,0,0,0,-0")).0, "Custom");
        assert_eq!(describe(Some("Unknown X"), None).1, "AutoEQ · Unknown X");
    }
    #[test]
    fn all_curves_round_trip_and_wrap() {
        for (i, (_, v)) in PRESETS.iter().enumerate().skip(1) {
            assert_eq!(index(Some(v)), Some(i));
        }
        assert_eq!(index(Some("0.0,0,0,0,0")), Some(1));
        assert_eq!(index(Some("1,2,3,4,0")), None);
        assert_eq!(step(Some(0), false), PRESETS.last().unwrap().1);
        assert_eq!(step(Some(PRESETS.len() - 1), true), "default");
    }
}
