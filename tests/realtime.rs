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

#[cfg(all(target_os = "linux", feature = "neural"))]
#[test]
fn ladspa_callback_publishes_live_readings_without_heap_work() {
    use hifi_curve::{
        live::Route,
        live_eq::{Curve, Session},
        meter::{self, Meter},
    };
    use std::{env, ffi::c_ulong, process::Command};
    use tympan_ladspa::raw::Descriptor;
    const CHILD: &str = "HIFI_CURVE_CALLBACK_TEST";
    // Exercise the exported ABI. Only an isolated child sees the plugin
    // environment, so other tests never inherit a meter or initial profile.
    if env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("hifi-curve");
        std::fs::create_dir(&dir).unwrap();
        let id = Session::fresh();
        let _control = id.create(&dir, Curve::parse(None).unwrap()).unwrap();
        let route = Route {
            source_hz: Some(48000),
            device_hz: Some(48000),
            streams: 1,
            ..Route::default()
        };
        for (adaptive, film) in [(false, false), (true, false), (true, true)] {
            let (file, _meter) = Meter::create_live(&dir, route, id, true, adaptive, film).unwrap();
            let name = file.path().file_name().unwrap().to_str().unwrap();
            let result = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "ladspa_callback_publishes_live_readings_without_heap_work",
                ])
                .env_clear()
                .env(CHILD, "1")
                .env("XDG_RUNTIME_DIR", root.path())
                .env(meter::ENV, name)
                .env(hifi_curve::START_PROFILE, "eq-air")
                .status()
                .unwrap();
            assert!(result.success());
            let reading = Meter::reading(&dir, name).unwrap();
            assert_eq!(reading.peak_guard_recent, Some(false));
            assert!(reading.air.is_some_and(|v| v.activity_percent > 0));
            assert!(reading.addition_tenths_db.is_some());
        }
        return;
    }

    unsafe extern "C" {
        fn ladspa_descriptor(index: c_ulong) -> *const Descriptor;
    }
    const BLOCK: usize = 480;
    let mut left: [f32; BLOCK] = std::array::from_fn(|i| 0.024 * probe::carriers(i, 48000));
    let mut right = left.map(|x| -x);
    let mut out_l = [0.; BLOCK];
    let mut out_r = [0.; BLOCK];
    let mut mode = Profile::Eq as u8 as f32;
    let mut latency = 0.;
    // SAFETY: The plugin exports descriptor 0. All six separate buffers
    // live through cleanup. Calls run serially on this test thread.
    unsafe {
        let d = ladspa_descriptor(0).as_ref().expect("plugin descriptor");
        let handle = d.instantiate.unwrap()(d, 48000);
        assert!(!handle.is_null());
        for (i, port) in [
            left.as_mut_ptr(),
            right.as_mut_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            &raw mut mode,
            &raw mut latency,
        ]
        .into_iter()
        .enumerate()
        {
            d.connect_port.unwrap()(handle, i as c_ulong, port);
        }
        d.activate.unwrap()(handle);
        let run = d.run.unwrap();
        COUNT.set(Some(0));
        run(handle, BLOCK as c_ulong);
        assert_eq!(latency, 0.);
        mode = Profile::EqAir as u8 as f32;
        std::hint::black_box(mode);
        for _ in 0..40 {
            run(handle, BLOCK as c_ulong);
        }
        let counted = COUNT.replace(None);
        d.deactivate.unwrap()(handle);
        d.cleanup.unwrap()(handle);
        assert!(latency == 240. || latency == 4336.);
        assert_eq!(counted, Some(0));
    }
}
