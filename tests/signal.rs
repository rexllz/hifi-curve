use hifi_curve::{Engine, Profile};
use std::f32::consts::TAU;

fn noise(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as i32 as f64 / 2147483648.) as f32
}

#[test]
fn no_crosstalk_or_spontaneous_audio() {
    for p in Profile::ALL.into_iter().filter(|p| p.available()) {
        let mut fx = Engine::new(48000, p);
        let mut state = 5012;
        for _ in 0..12000 {
            assert_eq!(fx.process([noise(&mut state), 0.])[1], 0.);
        }
        fx.reset();
        for _ in 0..12000 {
            assert_eq!(fx.process([0., 0.]), [0., 0.]);
        }
    }
}

#[test]
fn channel_exchange_and_antiphase_are_preserved() {
    for p in Profile::ALL.into_iter().filter(|p| p.available()) {
        let mut a = Engine::new(48000, p);
        let mut b = Engine::new(48000, p);
        let mut anti = Engine::new(48000, p);
        let mut seed = 917286;
        for _ in 0..24000 {
            let x = noise(&mut seed);
            let y = noise(&mut seed) * 0.5;
            let [l, r] = a.process([x, y]);
            let [r2, l2] = b.process([y, x]);
            assert!(
                (l - l2).abs().max((r - r2).abs()) < 1e-5,
                "asymmetric {p:?}"
            );
            let [u, v] = anti.process([x, -x]);
            assert!((u + v).abs() < 1e-5, "mono leakage {p:?}");
        }
    }
}

#[test]
fn adaptation_moves_smoothly_and_forgets_after_silence() {
    let mut fx = Engine::new(48000, Profile::Balanced);
    let mut seed = 46832;
    let mut prev = [0.; 5];
    for _ in 0..96000 {
        fx.process([noise(&mut seed) * 0.03, noise(&mut seed) * 0.03]);
        let correction = fx.adjustment();
        assert!(correction.iter().map(|n| n.abs()).sum::<f64>() <= 0.07000001);
        for (x, y) in correction.into_iter().zip(prev) {
            assert!((x - y).abs() < 2e-6);
        }
        prev = correction;
    }
    assert!(prev.iter().any(|n| n.abs() > 0.001));
    for _ in 0..72000 {
        fx.process([0.; 2]);
    }
    assert!(fx.adjustment().into_iter().all(|n| n.abs() < 1e-9));
}

#[test]
fn peak_conditions_are_linked_finite_and_bounded() {
    for rate in [32000, 44100, 48000, 88200, 96000, 176400, 192000, 384000] {
        let mut fx = Engine::new(rate, Profile::Balanced);
        let mut seed = 42517;
        for i in 0..24000 {
            let x = if i == 123 {
                f32::NAN
            } else if i == 151 {
                f32::INFINITY
            } else {
                noise(&mut seed) * 1.4
            };
            let [a, b] = fx.process([x, -x * 0.5]);
            assert!(
                a.abs() <= 0.89126 && b.abs() <= 0.89126,
                "{rate} {i}: {a},{b}"
            );
            assert!((b + 0.5 * a).abs() < 1e-6);
        }
    }
}

#[test]
fn bypass_and_unsupported_rates_are_transparent() {
    for (p, rate) in [
        (Profile::Bypass, 48000),
        (Profile::Game, 16000),
        (Profile::Balanced, 8000),
    ] {
        let mut fx = Engine::new(rate, p);
        assert_eq!(fx.latency(), 0);
        for x in [[1.2, -1.2], [-0., 0.001], [0.3, -0.33]] {
            assert_eq!(fx.process(x).map(f32::to_bits), x.map(f32::to_bits));
        }
    }
}

#[test]
fn voice_and_music_latency_is_reported_exactly() {
    for p in Profile::ALL.into_iter().filter(|p| p.available()) {
        for rate in [44100, 48000, 96000, 192000] {
            let mut fx = Engine::new(rate, p);
            let actual = (0..1024)
                .find(|i| {
                    let x = if *i == 0 { 0.20 } else { 0. };
                    fx.process([x, -x])[0].abs() > 0.05
                })
                .unwrap();
            assert_eq!(actual, fx.latency());
        }
    }
}

#[test]
fn high_rate_input_never_uses_48k_synthesis() {
    let mut a = Engine::new(96000, Profile::Air);
    let mut b = Engine::new(96000, Profile::Balanced);
    for i in 0..9600 {
        let x = [0.3 * (TAU * 7380. * i as f32 / 96000.).sin(), 0.];
        assert_eq!(a.process(x), b.process(x));
    }
}

#[cfg(feature = "neural")]
#[test]
fn air_does_not_turn_an_isolated_tone_into_a_chord() {
    use hifi_curve::neural::{N, Stream};
    let mut fx = Stream::default();
    let x: Vec<_> = (0..48000)
        .map(|i| [0.2 * (i as f32 * TAU * 7600. / 48000.).sin(), 0.])
        .collect();
    for (i, frame) in x.iter().enumerate() {
        let y = fx.push(*frame);
        if i >= N {
            assert_eq!(y, x[i - N]);
        }
    }
}
