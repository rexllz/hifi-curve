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
struct Job {
    fx: Engine,
    delay: usize,
    uses_air: bool,
    film: bool,
    limited: bool,
    position: usize,
    active: usize,
    meter: EbuR128,
}

#[derive(Default)]
struct Audio {
    source: Vec<Stereo>,
    job: Option<Box<Job>>,
    limited: Vec<Stereo>,
    rendered: Vec<Stereo>,
    // Integrated LUFS, dBTP, percent active, DSP delay in frames.
    stats: [f32; 4],
}

thread_local! { static LAB:RefCell<Audio>=RefCell::new(Audio::default()); }

#[unsafe(no_mangle)]
pub extern "C" fn reserve_input(frames: usize) -> *mut Stereo {
    LAB.with_borrow_mut(|lab| {
        lab.job = None;
        lab.rendered.clear();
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
pub extern "C" fn begin_audio(mode: usize, limited: bool, route: usize) -> bool {
    LAB.with_borrow_mut(|lab| {
        lab.job = None;
        lab.rendered.clear();
    });
    let profile = match mode {
        0 => Profile::Bypass,
        1 | 4 | 5 => Profile::AirOnly,
        2 => Profile::Eq,
        3 | 6 => Profile::EqAir,
        _ => return false,
    };
    if route > 3 {
        return false;
    }
    LAB.with_borrow_mut(|lab| {
        if lab.source.is_empty() {
            return false;
        }
        if limited && lab.limited.is_empty() {
            lab.limited = limit_10k(&lab.source);
        }
        let source = if limited { &lab.limited } else { &lab.source };
        let mut fx = Engine::new(RATE, profile);
        let film = matches!(mode, 5 | 6);
        if profile.uses_air() {
            fx = if film {
                fx.with_renderer(|| crate::neural::Stream::film(Some(source.len())))
            } else if mode == 4 {
                fx.with_routed_classic()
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
        lab.rendered.reserve(source.len());
        lab.job = Some(Box::new(Job {
            fx,
            delay,
            film,
            uses_air: profile.uses_air(),
            limited,
            active: 0,
            position: 0,
            meter: EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK).unwrap(),
        }));
        true
    })
}

// Work is bounded by the caller so a slow browser can service input and
// repaint between chunks. -1 means there is no job, 0 means more and 1 done.
#[unsafe(no_mangle)]
pub extern "C" fn render_step(budget: usize) -> i32 {
    LAB.with_borrow_mut(|lab| {
        let Some(job) = lab.job.as_mut().filter(|_| budget > 0) else {
            return -1;
        };
        let source = if job.limited {
            &lab.limited
        } else {
            &lab.source
        };
        let first = lab.rendered.len();
        let start = if job.film { job.delay } else { 0 };
        let total = source.len() + job.delay;
        let end = job.position.saturating_add(budget).min(total);
        for i in job.position..end {
            let y = job.fx.process(source.get(i).copied().unwrap_or([0.; 2]));
            if i >= job.delay {
                lab.rendered.push(y);
            }
            if (start..source.len() + start).contains(&i)
                && (i + 1 - start).is_multiple_of(HOP)
                && job.fx.report().is_some_and(|r| r.state == State::Extending)
            {
                job.active += HOP;
            }
        }
        job.position = end;
        if first < lab.rendered.len() {
            job.meter
                .add_frames_f32(lab.rendered[first..].as_flattened())
                .unwrap();
        }
        if end < total {
            return 0;
        }
        let peak = job
            .meter
            .true_peak(0)
            .unwrap_or(1.)
            .max(job.meter.true_peak(1).unwrap_or(1.))
            .max(1e-6);
        lab.stats = [
            job.meter.loudness_global().unwrap_or(f64::NEG_INFINITY) as f32,
            (20. * peak.log10()) as f32,
            if job.uses_air {
                100. * job.active as f32 / source.len() as f32
            } else {
                -1.
            },
            job.delay as f32,
        ];
        lab.job = None;
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_result() -> *const Stereo {
    LAB.with_borrow(|lab| {
        if lab.job.is_none() && !lab.source.is_empty() && lab.rendered.len() == lab.source.len() {
            lab.rendered.as_ptr()
        } else {
            std::ptr::null()
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn render_audio(mode: usize, limited: bool, route: usize) -> *const Stereo {
    if begin_audio(mode, limited, route) && render_step(usize::MAX) == 1 {
        audio_result()
    } else {
        std::ptr::null()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe;

    fn result() -> (Vec<Stereo>, [f32; 4]) {
        LAB.with_borrow(|lab| (lab.rendered.clone(), lab.stats))
    }

    #[test]
    fn classic_needs_one_confirmed_source_and_reports_actual_edits() {
        const COUNT: usize = 24000;
        assert!(!reserve_input(COUNT).is_null());
        LAB.with_borrow_mut(|lab| {
            for (i, sample) in lab.source.iter_mut().enumerate() {
                let x = 0.026 * probe::carriers(i, RATE as usize);
                *sample = [x, -x];
            }
        });
        assert!(!render_audio(0, false, 0).is_null());
        let original = result().0;
        for route in [0, 1, 2, 3] {
            assert!(!render_audio(4, false, route).is_null());
            let (output, stats) = result();
            assert_eq!(stats[3], 240.);
            assert_eq!(stats[2] > 0., route < 2);
            assert_eq!(output != original, route < 2);
        }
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
        render_audio(4, true, 0);
        let (_, classic) = result();
        assert_eq!(classic[3], 240.);
        assert!((0.0..=100.).contains(&classic[2]));
        render_audio(5, true, 0);
        let (film, stats) = result();
        assert_eq!(film.len(), dry.len());
        assert!(stats[2] > 0. && stats[2] <= 100.);
        assert_eq!(stats[3], 4336.);
        // Try short and uneven chunks, cancel, then replace an unfinished job.
        assert!(begin_audio(1, false, 1));
        assert_eq!(render_step(32), 0);
        assert!(audio_result().is_null());
        assert!(begin_audio(5, true, 0));
        assert_eq!(render_step(0), -1);
        assert_eq!(render_step(1), 0);
        while render_step(997) == 0 {
            assert!(audio_result().is_null());
        }
        assert!(!audio_result().is_null());
        assert_eq!(result().0, film);
        for (a, b) in result().1.into_iter().zip(stats) {
            assert!((a - b).abs() < 0.001, "stats {a} {b}");
        }
        assert_eq!(render_step(1), -1);
        assert!(begin_audio(5, true, 0));
        assert_eq!(render_step(7731), 0);
        assert!(!begin_audio(12, true, 0));
        assert!(audio_result().is_null());
        assert_ne!(film, dry);
        assert_ne!(film, wet);
        for route in [2, 3] {
            render_audio(4, true, route);
            assert_eq!(result().0, dry);
            assert_eq!(result().1[2], 0.);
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
