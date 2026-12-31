use hifi_curve::{Engine, Profile};
use std::f32::consts::TAU;

#[cfg(feature = "neural")]
#[path = "fixtures/air.rs"]
mod probe;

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

#[test]
fn game_preserves_nominal_samples_and_links_overloads() {
    let mut seed = 265;
    for rate in [44100, 48000, 96000, 192000] {
        let mut fx = Engine::new(rate, Profile::Game);
        assert_eq!(fx.latency(), 0);
        for _ in 0..12000 {
            let x = [noise(&mut seed), noise(&mut seed)];
            assert_eq!(fx.process(x).map(f32::to_bits), x.map(f32::to_bits));
        }
        assert_eq!(fx.process([2., -0.5]), [1., -0.25]);
        assert_eq!(fx.process([0.3, 0.1]), [0.3, 0.1]);
    }
}

#[test]
fn custom_curve_changes_game_but_not_reference() {
    let eq = [0., 0., 3., 0., 0.];
    let mut fx = Engine::new(48000, Profile::Game).with_eq(eq);
    let mut a = Engine::new(48000, Profile::Reference).with_eq(eq);
    let mut b = Engine::new(48000, Profile::Reference);
    let mut energy = 0.;
    for i in 0..9600 {
        let x = 0.1 * (TAU * 2300. * i as f32 / 48000.).sin();
        let pair = [x, -x];
        let out = fx.process(pair);
        assert_eq!(out[0], -out[1]);
        assert_eq!(a.process(pair), b.process(pair));
        if i >= 4800 {
            energy += out[0].powi(2);
        }
    }
    assert!((10. * (energy / 24.).log10() - 3.).abs() < 0.01);
}

#[test]
fn protected_profiles_have_unity_gain_until_peaks_need_attenuation() {
    for profile in [Profile::Balanced, Profile::Reference, Profile::Air] {
        if !profile.available() {
            continue;
        }
        for rate in [44100, 48000, 96000, 192000] {
            let mut fx = Engine::new(rate, profile).with_eq([0.; 5]);
            let delay = fx.latency();
            let mut peak = 0f32;
            for i in 0..(delay + 2048) {
                let x = match i {
                    0 => 0.125,
                    1024 => 1.25,
                    _ => 0.,
                };
                let [l, r] = fx.process([x, -0.5 * x]);
                if i == delay {
                    assert_eq!([l, r], [0.125, -0.0625], "{profile:?} at {rate}");
                }
                assert_eq!(r, -0.5 * l);
                peak = peak.max(l.abs());
            }
            assert!(
                (0.85..=0.89126).contains(&peak),
                "{profile:?} at {rate}: {peak}"
            );
        }
    }
}

#[test]
fn fixed_eq_has_no_attack_or_release_and_no_adaptation() {
    let mut eq = Engine::new(48000, Profile::Eq).with_eq([0.; 5]);
    for _ in 0..5000 {
        assert_eq!(eq.process([0.99, -0.2]), [0.99, -0.2]);
    }
    assert_eq!(eq.process([1.25, -0.625]), [1., -0.5]);
    assert_eq!(eq.process([0.99, -0.2]), [0.99, -0.2]);
    assert_eq!(eq.adjustment(), [0.; 5]);
}

#[cfg(feature = "neural")]
#[test]
fn air_and_eq_are_independent_and_follow_the_graph_clock() {
    for rate in [44100, 48000, 96000, 192000] {
        let mut air = Engine::new(rate, Profile::AirOnly);
        let mut both = Engine::new(rate, Profile::EqAir);
        let mut eq = Engine::new(rate, Profile::Eq);
        let mut model = hifi_curve::neural::Stream::default();
        let mut seed = 19;
        let mut changed = false;
        for _ in 0..12000 {
            let x = [noise(&mut seed) * 0.2, 0.1];
            let y = if rate == 48000 { model.push(x) } else { x };
            assert_eq!(air.process(x), y);
            let z = eq.process(y);
            assert_eq!(both.process(x), z);
            changed |= z != y;
        }
        assert!(changed);
        assert_eq!(air.latency(), if rate == 48000 { 240 } else { 0 });
        assert_eq!(both.latency(), air.latency());
    }
}

#[cfg(feature = "neural")]
#[test]
fn optional_air_bridge_preserves_the_original_rate_and_resets() {
    for (rate, lag) in [
        (44100, 368),
        (48000, 240),
        (88200, 588),
        (96000, 640),
        (176400, 1176),
        (192000, 1280),
    ] {
        let mut air = Engine::for_graph(rate, Profile::AirOnly, true);
        let mut both = Engine::for_graph(rate, Profile::EqAir, true);
        let mut eq = Engine::new(rate, Profile::Eq);
        assert_eq!(air.latency(), lag);
        assert_eq!(both.latency(), lag);
        let mut delta = 0f32;
        let src: Vec<_> = (0..rate)
            .map(|i| [0.04 * probe::carriers(i as usize, rate as usize), 0.])
            .collect();
        for (i, x) in src.iter().enumerate() {
            let y = air.process(*x);
            assert_eq!(y[1], 0.);
            assert_eq!(both.process(*x), eq.process(y));
            if i >= lag * 2 {
                delta = delta.max((y[0] - src[i - lag][0]).abs());
            }
        }
        assert!(delta > 1e-5, "no synthesis at {rate}, peak {delta}");
        air.reset();
        for i in 0..lag * 3 {
            let v = if i == 0 { [0.25, -0.125] } else { [0.; 2] };
            assert_eq!(
                air.process(v),
                if i == lag { [0.25, -0.125] } else { [0.; 2] }
            );
        }
    }
}

#[cfg(feature = "neural")]
#[test]
fn multirate_skips_unknown_clocks_and_legacy_air() {
    for hz in [16000, 32000, 50000, 123457, 384000, u32::MAX] {
        for p in [Profile::AirOnly, Profile::EqAir] {
            assert_eq!(p.plan(hz, true), p.plan(hz, false));
        }
    }
    for hz in hifi_curve::HIGH_RATES {
        assert_eq!(Profile::Air.plan(hz, true), Profile::Air.plan(hz, false));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn interrupted_eq_changes_follow_the_interpolation_of_warm_filters_exactly() {
    let from = [-4., 2.5, 0.75, 1., -2.];
    let to = [3.25, -0.25, -2.75, 4., 1.5];
    let mut bypass = Engine::new(48000, Profile::Bypass);
    assert!(!bypass.retune(from));
    for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
        let eq = |curve| Engine::new(rate, Profile::Eq).with_eq(curve);
        let (mut a, mut b, mut test) = (eq(from), eq(to), eq(from));
        let period = rate / 50;
        let mut weight = 0.;
        let mut state = 37;
        for i in 0..6 * period {
            let t = f64::from(i) / f64::from(period);
            if i == period || i == 3 * period {
                assert!(test.retune(to));
            }
            if i == period * 3 / 2 {
                assert!(test.retune(from));
            }
            if i == period * 2 || i == period * 3 + 1 {
                assert!(!test.retune([f64::NAN; 5]));
                assert!(!test.retune([4.01; 5]));
            }
            if (1.0..1.5).contains(&t) || (3.0..4.0).contains(&t) {
                weight += 1. / f64::from(period);
            }
            if (1.5..2.5).contains(&t) {
                weight -= 0.5 / f64::from(period);
            }
            let input = [noise(&mut state) * 0.1, noise(&mut state) * 0.1];
            let (x, y, z) = (a.process(input), b.process(input), test.process(input));
            for ch in 0..2 {
                let expected = f64::from(x[ch]) * (1. - weight) + f64::from(y[ch]) * weight;
                assert!(
                    (f64::from(z[ch]) - expected).abs() < 4e-8,
                    "sample {i} at {rate}"
                );
            }
            if t >= 4. {
                assert_eq!(z, y);
            }
        }
        assert!(test.retune(from));
        test.reset();
        a.reset();
        for _ in 0..period {
            let input = [noise(&mut state) * 0.2, noise(&mut state) * 0.2];
            assert_eq!(test.process(input), a.process(input));
        }
    }
}
