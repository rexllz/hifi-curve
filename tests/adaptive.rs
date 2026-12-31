#![cfg(feature = "neural")]
use hifi_curve::{
    Engine, Profile,
    adaptive::Network,
    live::{Route, State},
    neural::N,
};
#[path = "fixtures/air.rs"]
mod probe;

fn processor() -> Engine {
    Engine::for_graph(48_000, Profile::AirOnly, true).with_adaptive(Network::bundled())
}
fn route(rate: u32) -> Route {
    Route {
        device_hz: Some(rate),
        source_hz: Some(48000),
        streams: 1,
        wireless: false,
    }
}
fn tone(t: usize) -> [f32; 2] {
    let x = 0.03 * probe::carriers(t % 480, 48000);
    [x, -x]
}

#[test]
fn a_nominally_identical_stream_changes_with_content_and_output() {
    let mut fx = processor();
    assert_eq!(fx.latency(), N);
    fx.set_route(route(48000));
    let mut changed = false;
    for i in 0..N * 32 {
        let [a, b] = fx.process(tone(i));
        assert_eq!(a, -b);
        if i >= N {
            changed |= (a - tone(i - N)[0]).abs() > 1e-6;
        }
    }
    let active = fx.report().unwrap();
    assert!(changed && active.activity_percent > 5, "{active:?}");
    assert!(active.edge_hz.is_some_and(|e| (12000..=15000).contains(&e)));
    // No client restart or clock change. The current sink becomes narrow.
    fx.set_route(route(16000));
    for i in N * 32..N * 48 {
        let y = fx.process(tone(i));
        if i >= N * 34 {
            assert_eq!(y, tone(i - N));
        }
    }
    assert_eq!(fx.report().unwrap().state, State::DeviceLimit);
    fx.set_route(Route {
        wireless: true,
        ..route(48000)
    });
    for i in N * 48..N * 64 {
        fx.process(tone(i));
    }
    assert_eq!(fx.report().unwrap().ceiling_hz, 18000);
    assert!(fx.report().unwrap().activity_percent > 5);
    for i in 0..N * 24 {
        let y = fx.process([0.; 2]);
        if i >= 2 * N {
            assert_eq!(y, [0.; 2]);
        }
    }
    assert_eq!(fx.report().unwrap().state, State::Quiet);
    assert_eq!(fx.report().unwrap().activity_percent, 0);
}

#[test]
fn silence_tones_and_wide_noise_are_unchanged_after_alignment() {
    let mut fx = processor();
    let mut rng = 9328571u32;
    let mut noise = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as i32 as f32 * 1e-10
    };
    for signal in 0..4 {
        fx.reset();
        let input: Vec<_> = (0..N * 48)
            .map(|i| {
                let v = (i as f32 * 1.182).sin() * 0.2;
                match signal {
                    0 => [0.; 2],
                    1 => [v, 0.],
                    2 => [noise(), noise()],
                    _ => [noise() * 0.00001, 0.],
                }
            })
            .collect();
        for (i, x) in input.iter().copied().enumerate() {
            let y = fx.process(x);
            let target = if i < N { [0.; 2] } else { input[i - N] };
            assert_eq!(y, target, "signal {signal} at {i}");
        }
        assert_eq!(fx.report().unwrap().activity_percent, 0);
    }
}

#[test]
fn stereo_is_linked_and_multiple_streams_get_a_gentler_correction() {
    let energy = |r: Route| {
        let mut fx = processor();
        fx.set_route(r);
        let mut delta = 0.;
        for i in 0..N * 30 {
            let [x, _] = tone(i);
            let [a, b] = fx.process([x, 0.]);
            assert_eq!(b, 0.);
            if i > N * 12 {
                delta += (a - tone(i - N)[0]).powi(2);
            }
        }
        delta
    };
    let solo = energy(route(48000));
    let mixed = energy(Route {
        streams: 2,
        source_hz: None,
        ..route(48000)
    });
    let wireless = energy(Route {
        wireless: true,
        ..route(48000)
    });
    assert!(solo > 0. && wireless > 0. && mixed > 0.);
    assert!(
        mixed < solo * 0.5 && wireless < solo * 0.75,
        "{solo} {mixed} {wireless}"
    );
}

#[test]
fn opt_in_preserves_profile_and_delay_contracts() {
    for rate in [
        32000, 44100, 48000, 64000, 88200, 96000, 176400, 192000, 384000,
    ] {
        for profile in [Profile::AirOnly, Profile::EqAir] {
            let mut fx = Engine::for_graph(rate, profile, true).with_adaptive(Network::bundled());
            let (effective, delay) = profile.plan(rate, true);
            assert_eq!(fx.latency(), delay);
            for _ in 0..rate / 100 {
                fx.process([0.; 2]);
            }
            assert_eq!(fx.report().is_some(), effective.uses_air());
            fx.reset();
            assert!(fx.report().is_none());
        }
    }
}
