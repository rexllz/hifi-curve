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
        ..Route::default()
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
    fx.set_route(route(48000));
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
fn stereo_is_linked_and_multiple_streams_are_left_alone() {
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
    assert!(solo > 0. && wireless > 0.);
    assert_eq!(mixed, 0.);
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

#[test]
fn unverified_routes_clear_overlap_immediately_without_losing_dry_or_eq() {
    use hifi_curve::live::Guard;
    for rate in [44100u32, 48000, 88200, 96000, 176400, 192000] {
        let verified = route(rate);
        let mut fx =
            Engine::for_graph(rate, Profile::AirOnly, true).with_adaptive(Network::bundled());
        let mut both =
            Engine::for_graph(rate, Profile::EqAir, true).with_adaptive(Network::bundled());
        let mut eq = Engine::new(rate, Profile::Eq);
        let sample = |i: usize| {
            let x = 0.03 * probe::carriers(i % (rate as usize / 10), rate as usize);
            [x, -x]
        };
        let mut i = 0;
        let delay = fx.latency();
        for (r, reason) in [
            (
                Route {
                    streams: 0,
                    ..verified
                },
                State::NoRoute,
            ),
            (
                Route {
                    source_hz: None,
                    ..verified
                },
                State::NoRoute,
            ),
            (
                Route {
                    device_hz: None,
                    ..verified
                },
                State::NoRoute,
            ),
            (
                Route {
                    guard: Guard::Speech,
                    ..verified
                },
                State::Speech,
            ),
            (
                Route {
                    guard: Guard::Concurrent,
                    ..verified
                },
                State::Mixed,
            ),
            (
                Route {
                    guard: Guard::Incomplete,
                    ..verified
                },
                State::NoRoute,
            ),
            (
                Route {
                    streams: 3,
                    ..verified
                },
                State::Mixed,
            ),
            (route(16000), State::DeviceLimit),
        ] {
            fx.set_route(verified);
            let mut active = false;
            for _ in 0..rate / 6 + 3 {
                let x = sample(i);
                let y = fx.process(x);
                active |= i >= delay && y != sample(i - delay);
                // EQ-only fallback and its reference must start with the same history.
                both.process(x);
                eq.process(if i < delay {
                    [0.; 2]
                } else {
                    sample(i - delay)
                });
                i += 1;
            }
            assert!(active, "never extended after recovery at {rate}");
            fx.set_route(r);
            both.set_route(r);
            assert_eq!(fx.report().unwrap().state, reason);
            for _ in 0..delay * 3 + 7 {
                let dry = sample(i - delay);
                assert_eq!(fx.process(sample(i)), dry);
                assert_eq!(both.process(sample(i)), eq.process(dry));
                i += 1;
            }
            let report = fx.report().unwrap();
            assert_eq!(report.state, reason);
            assert_eq!(report.activity_percent, 0);
        }
    }
}

#[test]
fn future_context_delay_tracks_each_dry_sample_and_resets() {
    use hifi_curve::{adaptive::Context, neural::Stream};
    let mut fx = Stream::lookahead(Network::bundled());
    let delay = N + Context::DELAY;
    assert_eq!(fx.latency(), delay);
    for offset in [0, 17, 123] {
        fx.reset();
        fx.set_route(Route::default());
        for i in 0..delay * 4 + offset {
            let actual = fx.push(tone(i + offset));
            let expected = i.checked_sub(delay).map_or([0.; 2], |j| tone(j + offset));
            assert_eq!(actual, expected);
        }
    }
    fx.reset();
    fx.set_route(route(48000));
    let mut changed = false;
    for i in 0..delay * 8 + 19 {
        let y = fx.push(tone(i));
        if i < delay {
            assert_eq!(y, [0.; 2]);
        } else {
            changed |= y != tone(i - delay);
        }
    }
    assert!(changed);
    fx.set_route(Route::default());
    for i in delay * 8 + 19..delay * 11 {
        assert_eq!(fx.push(tone(i)), tone(i - delay));
    }
}
