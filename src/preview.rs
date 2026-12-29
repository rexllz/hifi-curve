//! Browser listening adapter. Only compiled for the standalone offline page.
//! The front end supplies interleaved 48 kHz floats and copies out each result.
use crate::{Engine, Profile, Stereo};
use ebur128::{EbuR128, Mode};
use std::cell::RefCell;

#[derive(Default)]
struct Audio {
    source: Vec<Stereo>,
    rendered: Vec<Stereo>,
    stats: [f32; 7],
}

thread_local! { static LAB:RefCell<Audio>=RefCell::new(Audio::default()); }

#[unsafe(no_mangle)]
pub extern "C" fn reserve_input(frames: usize) -> *mut Stereo {
    if !(24000..=48000 * 20).contains(&frames) {
        return std::ptr::null_mut();
    }
    LAB.with_borrow_mut(|lab| {
        lab.source.resize(frames, [0.; 2]);
        lab.source.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn statistics() -> *const f32 {
    LAB.with_borrow(|lab| lab.stats.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn render_audio(mode: usize) -> *const Stereo {
    let Some(profile) = Profile::ALL.get(mode).copied().filter(|p| p.available()) else {
        return std::ptr::null();
    };
    LAB.with_borrow_mut(|lab| {
        if lab.source.is_empty() {
            return std::ptr::null();
        }
        let mut fx = Engine::new(48000, profile);
        let delay = fx.latency();
        lab.rendered.clear();
        lab.rendered.extend(
            lab.source
                .iter()
                .copied()
                .chain(std::iter::repeat_n([0.; 2], delay))
                .map(|x| fx.process(x))
                .skip(delay),
        );
        let mut meter = EbuR128::new(2, 48000, Mode::I | Mode::TRUE_PEAK).unwrap();
        meter.add_frames_f32(lab.rendered.as_flattened()).unwrap();
        lab.stats[0] = meter.loudness_global().unwrap_or(-100.) as f32;
        lab.stats[1] = (20.
            * meter
                .true_peak(0)
                .unwrap_or(1.)
                .max(meter.true_peak(1).unwrap_or(1.))
                .max(1e-6)
                .log10()) as f32;
        for (dst, value) in lab.stats[2..].iter_mut().zip(fx.adjustment()) {
            *dst = value as f32;
        }
        lab.rendered.as_ptr()
    })
}
