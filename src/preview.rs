//! Small WebAssembly interface for the self-contained listening room.
//! Simulated playback uses the same route checks, curve and renderer as Linux.
use crate::{
    Engine, Profile, Stereo,
    adaptive::Network,
    audition::limit_10k,
    live::{Route, State},
    neural::HOP,
};
use ebur128::{EbuR128, Mode};
use std::cell::RefCell;

const RATE: u32 = 48_000;
#[derive(Default)]
struct Audio {
    source: Vec<Stereo>,
    limited: Vec<Stereo>,
    rendered: Vec<Stereo>,
    // Integrated LUFS, dBTP, percent active, DSP delay in frames.
    stats: [f32; 4],
}

thread_local! { static LAB:RefCell<Audio>=RefCell::new(Audio::default()); }

#[unsafe(no_mangle)]
pub extern "C" fn reserve_input(frames: usize) -> *mut Stereo {
    LAB.with_borrow_mut(|lab| {
        lab.limited.clear();
        lab.source.clear();
        if !(RATE as usize / 2..=RATE as usize * 20).contains(&frames) {
            return std::ptr::null_mut();
        }
        lab.source.resize(frames, [0.; 2]);
        lab.source.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn statistics() -> *const f32 {
    LAB.with_borrow(|lab| lab.stats.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn render_audio(mode: usize, limited: bool, route: usize) -> *const Stereo {
    let (profile, adaptive) = match mode {
        0 => (Profile::Bypass, false),
        1 => (Profile::AirOnly, true),
        2 => (Profile::Eq, false),
        3 => (Profile::EqAir, true),
        4 => (Profile::AirOnly, false),
        5 => (Profile::AirOnly, true),
        6 => (Profile::EqAir, true),
        _ => return std::ptr::null(),
    };
    if route > 3 {
        return std::ptr::null();
    }
    LAB.with_borrow_mut(|lab| {
        if lab.source.is_empty() {
            return std::ptr::null();
        }
        if limited && lab.limited.is_empty() {
            lab.limited = limit_10k(&lab.source);
        }
        let source = if limited { &lab.limited } else { &lab.source };
        let mut fx = Engine::new(RATE, profile);
        let film = matches!(mode, 5 | 6);
        if adaptive {
            fx = if film {
                fx.with_renderer(|| crate::neural::Stream::film(Some(source.len())))
            } else {
                fx.with_adaptive(Network::bundled())
            };
            fx.set_route(Route {
                source_hz: (route != 3).then_some(RATE),
                device_hz: Some(RATE),
                streams: if route == 2 { 2 } else { 1 },
                wireless: route == 1,
                ..Route::default()
            });
        }
        let delay = fx.latency();
        let mut active = 0;
        lab.rendered.clear();
        for (i, x) in source
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.; 2], delay))
            .enumerate()
        {
            let y = fx.process(x);
            if i >= delay {
                lab.rendered.push(y);
            }
            let start = if film { delay } else { 0 };
            if (start..source.len() + start).contains(&i)
                && (i + 1 - start).is_multiple_of(HOP)
                && fx.report().is_some_and(|r| r.state == State::Extending)
            {
                active += HOP;
            }
        }
        let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK).unwrap();
        meter.add_frames_f32(lab.rendered.as_flattened()).unwrap();
        let peak = meter
            .true_peak(0)
            .unwrap_or(1.)
            .max(meter.true_peak(1).unwrap_or(1.))
            .max(1e-6);
        lab.stats = [
            meter.loudness_global().unwrap_or(f64::NEG_INFINITY) as f32,
            (20. * peak.log10()) as f32,
            if adaptive {
                100. * active as f32 / source.len() as f32
            } else {
                -1.
            },
            delay as f32,
        ];
        lab.rendered.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result() -> (Vec<Stereo>, [f32; 4]) {
        LAB.with_borrow(|lab| (lab.rendered.clone(), lab.stats))
    }

    #[test]
    fn room_uses_real_route_and_delay_compensated_render() {
        assert!(reserve_input(0).is_null());
        assert!(render_audio(0, true, 0).is_null());
        assert!(!reserve_input(48_123).is_null());
        let clip = include_bytes!("../control/assets/minifunk.pcm");
        LAB.with_borrow_mut(|lab| {
            for (sample, bits) in lab
                .source
                .as_flattened_mut()
                .iter_mut()
                .zip(clip.as_chunks::<2>().0)
            {
                *sample = f32::from(i16::from_le_bytes(*bits)) / 32768.;
            }
        });
        assert!(render_audio(7, true, 0).is_null());
        assert!(render_audio(3, true, 4).is_null());
        render_audio(0, true, 0);
        let (dry, stats) = result();
        assert_eq!(dry.len(), 48_123);
        assert!(stats[0].is_finite() && stats[1] < 0.);
        render_audio(1, true, 0);
        let (wet, stats) = result();
        assert_eq!(wet.len(), dry.len());
        assert!(stats[2] > 0. && stats[2] <= 100.);
        assert_eq!(stats[3], 240.);
        assert_ne!(wet, dry);
        render_audio(5, true, 0);
        let (film, stats) = result();
        assert_eq!(film.len(), dry.len());
        assert!(stats[2] > 0. && stats[2] <= 100.);
        assert_eq!(stats[3], 4336.);
        assert_ne!(film, dry);
        assert_ne!(film, wet);
        for route in [2, 3] {
            render_audio(1, true, route);
            assert_eq!(result().0, dry);
            assert_eq!(result().1[2], 0.);
            render_audio(2, true, route);
            let eq = result().0;
            render_audio(3, true, route);
            assert_eq!(result().0, eq);
            assert_ne!(eq, dry);
            render_audio(5, true, route);
            assert_eq!(result().0, dry);
            assert_eq!(result().1[2], 0.);
            render_audio(6, true, route);
            assert_eq!(result().0, eq);
        }
        render_audio(1, true, 0);
        assert_eq!(result().0, wet);
        assert!(reserve_input(960_001).is_null());
        assert!(render_audio(0, true, 0).is_null());
    }
}
