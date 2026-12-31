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
fn classic_reports_real_edits_and_keeps_the_original_verified_wired_mix() {
    for rate in [44100, 48000, 96000, 192000] {
        let create = || Engine::for_graph(rate, Profile::AirOnly, true);
        let mut original = create();
        let mut managed = create().with_routed_classic();
        let stimulus = |i: usize| {
            let x = 0.036 * probe::carriers(i % (rate as usize / 10), rate as usize);
            [x, -x]
        };
        managed.set_route(route(rate));
        let delay = managed.latency();
        assert_eq!(delay, original.latency());
        let mut active = false;
        for i in 0..rate as usize / 4 + 13 {
            let x = stimulus(i);
            let y = managed.process(x);
            assert_eq!(y, original.process(x));
            if i >= delay {
                active |= y != stimulus(i - delay);
            }
        }
        let report = managed.report().unwrap();
        assert!(active && report.activity_percent > 0, "{rate} {report:?}");
        assert_eq!(report.edge_hz, None);
        assert_eq!(report.ceiling_hz, 20000);
        assert_eq!(original.report(), None);
        managed.set_route(Route {
            wireless: true,
            ..route(rate)
        });
        assert_eq!(managed.report().unwrap().ceiling_hz, 18000);
        managed.set_route(route(28000));
        assert_eq!(managed.report().unwrap().state, State::DeviceLimit);
        managed.reset();
        assert!(managed.report().is_none());
        for i in 0..(rate as usize / 8 + 37) {
            let y = managed.process(stimulus(i));
            assert_eq!(
                y,
                if i < delay {
                    [0.; 2]
                } else {
                    stimulus(i - delay)
                }
            );
        }
        assert_eq!(managed.report().unwrap().activity_percent, 0);
    }
}

#[test]
fn classic_waits_for_a_route_and_ignores_an_unconfirmed_first_stream() {
    let mut fx = Engine::new(48000, Profile::AirOnly).with_routed_classic();
    for i in 0..N * 33 + 79 {
        assert_eq!(
            fx.process(tone(i)),
            if i < N { [0.; 2] } else { tone(i - N) }
        );
    }
    assert_eq!(fx.report().unwrap().state, State::NoRoute);
    fx.set_route(route(48000));
    for _ in 0..N * 5 {
        fx.process([0.; 2]);
    }
    assert_eq!(fx.report().unwrap().state, State::Quiet);
    assert_eq!(fx.report().unwrap().activity_percent, 0);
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
    let playing = fx.report().unwrap().activity_percent;
    assert!(playing > 5);
    for i in 0..N * 24 {
        let y = fx.process([0.; 2]);
        if i >= 2 * N {
            assert_eq!(y, [0.; 2]);
        }
    }
    assert_eq!(fx.report().unwrap().state, State::Quiet);
    // At 120 ms the signal is silent but the 200 ms activity estimate
    // still includes part of the preceding passage.
    let recent = fx.report().unwrap().activity_percent;
    assert!(recent > 0 && recent < playing);
    for _ in 0..48000 {
        assert_eq!(fx.process([0.; 2]), [0.; 2]);
    }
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
    for model in ["classic", "adaptive", "film"] {
        for rate in [44100u32, 48000, 88200, 96000, 176400, 192000] {
            let verified = route(rate);
            let renderer = |profile| {
                let fx = Engine::for_graph(rate, profile, true);
                match model {
                    "classic" => fx.with_routed_classic(),
                    "film" => fx.with_film(),
                    _ => fx.with_adaptive(Network::bundled()),
                }
            };
            let mut fx = renderer(Profile::AirOnly);
            let mut both = renderer(Profile::EqAir);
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
                        guard: Guard::Indirect,
                        ..verified
                    },
                    State::Indirect,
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
                assert!(
                    active,
                    "never extended after recovery at {rate} with {model}"
                );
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

#[test]
fn film_preserves_output_timing_for_unsupported_clocks_and_all_bridges() {
    for (rate, delay) in [
        (32_000, 0),
        (44_100, 4131),
        (48_000, 4336),
        (50_300, 0),
        (88_200, 8115),
        (96_000, 8832),
        (176_400, 16229),
        (192_000, 17664),
        (384_000, 0),
    ] {
        let profile = Profile::AirOnly;
        let mut fx = Engine::for_graph(rate, profile, true).with_film();
        assert_eq!(fx.latency(), delay);
        assert_eq!(profile.plan_for(rate, true, true).1, delay);
        for i in 0..delay + 657 {
            let input = if i == 0 { [-0.671, 0.215] } else { [0.; 2] };
            assert_eq!(
                fx.process(input),
                if i == delay { [-0.671, 0.215] } else { [0.; 2] }
            );
        }
        // Both construction orders must select the right bridge.
        let fast = fx.with_adaptive(Network::bundled());
        assert_eq!(fast.latency(), profile.plan(rate, true).1);
        assert_eq!(fast.with_film().latency(), delay);
        assert_eq!(Profile::Eq.plan_for(rate, true, true), (Profile::Eq, 0));
    }
}

#[test]
fn film_does_not_leak_held_audio_or_a_prior_revision_into_the_next_scene() {
    use hifi_curve::neural::Stream;
    let first = route(48000);
    let second = Route {
        source_hz: Some(44_100),
        ..first
    };
    let mut fx = Stream::film(None);
    let delay = fx.latency();
    for offset in [0, 23, 511] {
        fx.reset();
        fx.set_route(first);
        let change = delay * 3 + offset;
        for i in 0..change {
            let y = fx.push(tone(i));
            assert_eq!(y[0], -y[1]);
            if i < delay {
                assert_eq!(y, [0.; 2]);
            }
        }
        assert!(fx.report().unwrap().activity_percent > 0);
        fx.set_route(second);
        assert_eq!(fx.report().unwrap().activity_percent, 0);
        for i in change..change + delay * 3 {
            let y = fx.push([0.; 2]);
            let expected = if i - change < delay {
                tone(i - delay)
            } else {
                [0.; 2]
            };
            assert_eq!(y, expected, "reassigned route at {i}");
        }
        assert_eq!(fx.report().unwrap().state, State::Quiet);
    }
}

#[test]
fn film_handles_finite_clips_reset_and_extreme_levels() {
    use hifi_curve::neural::Stream;
    let len = 17319;
    let mut fx = Stream::film(Some(len));
    fx.set_route(route(48000));
    let delay = fx.latency();
    let render = |fx: &mut Stream| {
        (0..len + delay)
            .map(|i| {
                let y = fx.push(if i < len { tone(i) } else { [0.; 2] });
                if i < delay {
                    assert_eq!(y, [0.; 2]);
                }
                y
            })
            .skip(delay)
            .collect::<Vec<_>>()
    };
    let result = render(&mut fx);
    assert_eq!(result.len(), len);
    assert!(result.iter().enumerate().any(|(i, &y)| y != tone(i)));
    fx.reset();
    assert!(fx.report().is_none());
    assert_eq!(render(&mut fx), result);
    let mut live = Stream::film(None);
    live.set_route(route(48000));
    assert_eq!(render(&mut live)[..len - delay], result[..len - delay]);
    let mut fx = Engine::new(48000, Profile::EqAir).with_film();
    fx.set_route(route(48000));
    for i in 0..len {
        let x = match i % 1911 {
            0 => [f32::NAN, f32::INFINITY],
            1 => [-f32::MAX, f32::MAX],
            _ => tone(i).map(|v| v * 8.),
        };
        assert!(fx.process(x).iter().all(|v| v.is_finite() && v.abs() <= 1.));
    }
}
