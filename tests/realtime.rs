//! Count heap work on the callback thread, including the first frame and reset.
use hifi_curve::{Engine, Profile};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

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
