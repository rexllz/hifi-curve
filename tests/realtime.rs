//! Count heap work on the callback thread, including the first frame and reset.
use hifi_curve::{Engine, Profile};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

#[cfg(feature = "neural")]
#[path = "fixtures/air.rs"]
mod probe;

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

struct Tracking;
fn record() {
    let _ = COUNT.try_with(|n| {
        if let Some(current) = n.get() {
            n.set(Some(current + 1));
        }
    });
}

// SAFETY: every allocation and release is delegated unchanged to System.
// The counter only uses statically initialized thread-local scalar storage.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        // SAFETY: forwarding the original layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record();
        // SAFETY: forwarding the original allocation and layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOC: Tracking = Tracking;

#[test]
fn callback_does_no_heap_work() {
    for p in Profile::ALL.into_iter().filter(|p| p.available()) {
        let mut fx = Engine::new(48000, p);
        COUNT.set(Some(0));
        for i in 0..48000 {
            let a = i as f32 * 0.137;
            let x = [
                (a * 7.).sin() * 0.5 + (a * 9.).sin() * 0.3,
                (a * 8.).cos() * 0.4,
            ];
            std::hint::black_box(fx.process(x));
        }
        fx.reset();
        assert_eq!(COUNT.replace(None), Some(0), "{p:?} performed heap work");
    }
}

#[cfg(feature = "neural")]
#[test]
fn multirate_is_allocation_free_even_on_fractional_clocks() {
    for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
        let mut fx = Engine::for_graph(rate, Profile::EqAir, true);
        // All probe frequencies are multiples of 100 Hz. Replay one period
        // long enough for the gate and synthesis path to engage.
        let period: Vec<_> = (0..rate as usize / 100)
            .map(|i| 0.04 * probe::carriers(i, rate as usize))
            .collect();
        COUNT.set(Some(0));
        for &x in period.iter().cycle().take(rate as usize) {
            std::hint::black_box(fx.process([x, -x]));
        }
        fx.reset();
        assert_eq!(COUNT.replace(None), Some(0), "heap work at {rate}");
    }
}

#[cfg(feature = "neural")]
#[test]
fn managed_route_changes_and_meter_do_no_heap_work() {
    use hifi_curve::{adaptive::Network, live::Route};
    for model in ["classic", "adaptive", "film"] {
        for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
            let fx = Engine::for_graph(rate, Profile::EqAir, true);
            let mut fx = match model {
                "classic" => fx.with_routed_classic(),
                "film" => fx.with_film(),
                _ => fx.with_adaptive(Network::bundled()),
            };
            let period: Vec<_> = (0..rate as usize / 100)
                .map(|i| 0.04 * probe::carriers(i, rate as usize))
                .collect();
            COUNT.set(Some(0));
            let mut active = false;
            for (i, &x) in period.iter().cycle().take(period.len() * 32).enumerate() {
                if i % period.len() == 0 {
                    fx.set_route(Route {
                        wireless: i > period.len() * 16,
                        streams: 1,
                        device_hz: Some(rate),
                        source_hz: Some(48000),
                        ..Route::default()
                    });
                }
                std::hint::black_box(fx.process([x, -x]));
                active |= fx.report().is_some_and(|r| r.activity_percent > 0);
            }
            fx.reset();
            assert_eq!(
                COUNT.replace(None),
                Some(0),
                "adaptive allocation at {rate}, renderer {model}"
            );
            assert!(
                active,
                "allocation test never engaged at {rate}, renderer {model}"
            );
            assert_eq!(fx.report(), None);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_curve_switch_including_the_shared_word_needs_no_heap_work() {
    use hifi_curve::live_eq::{Curve, Session};
    let tmp = tempfile::tempdir().unwrap();
    let id = Session::fresh();
    let auto = Curve::parse(None).unwrap();
    let manual = Curve::parse(Some("0.25,-1.5,4,-3.75,0")).unwrap();
    let _file = id.create(tmp.path(), auto).unwrap();
    let writer = id.connect(tmp.path()).unwrap();
    let reader = id.connect(tmp.path()).unwrap();
    for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
        let mut fx = Engine::new(rate, Profile::Eq);
        COUNT.set(Some(0));
        for (old, next) in [(auto, manual), (manual, auto)] {
            writer.update(old, next).unwrap();
            let selection = reader.current().unwrap();
            assert_eq!(selection, next);
            assert!(fx.retune(selection.manual().unwrap_or(hifi_curve::eq::BASE_DB)));
            for _ in 0..rate / 40 {
                std::hint::black_box(fx.process([0.5, -0.2]));
            }
        }
        fx.reset();
        assert_eq!(
            COUNT.replace(None),
            Some(0),
            "heap work during update at {rate}"
        );
    }
}
