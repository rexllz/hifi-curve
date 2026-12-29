//! Standalone Windows test client for the private Wine fixture. No SDK or CRT
//! startup code is needed. Build instructions are in docs/results.md.
#![no_std]
#![no_main]

use core::{
    ffi::{c_char, c_void},
    ptr::{null, null_mut},
};

type Ptr = *mut c_void;
type Hr = i32;
const RATE: usize = 48000;

// COFF marker for floating point code. This executable omits the CRT startup.
#[unsafe(no_mangle)]
static _fltused: i32 = 0;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ExitProcess(code: u32) -> !;
    fn Sleep(ms: u32);
    fn GetFileAttributesA(path: *const c_char) -> u32;
    fn GetEnvironmentVariableA(name: *const c_char, out: *mut u8, size: u32) -> u32;
}
#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Ptr, model: u32) -> Hr;
    fn CoUninitialize();
}
#[link(name = "xaudio2_8", kind = "raw-dylib")]
unsafe extern "system" {
    fn XAudio2Create(engine: *mut Ptr, flags: u32, processor: u32) -> Hr;
}
#[link(name = "msvcrt", kind = "raw-dylib")]
unsafe extern "C" {
    fn sin(x: f64) -> f64;
}

// WAVEFORMATEX and XAUDIO2_BUFFER have one-byte packing.
#[repr(C, packed)]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_per_sec: u32,
    align: u16,
    bits: u16,
    extra: u16,
}
#[repr(C, packed)]
struct Buffer {
    flags: u32,
    size: u32,
    samples: *const u8,
    begin: u32,
    frames: u32,
    loop_begin: u32,
    loop_frames: u32,
    repeats: u32,
    context: Ptr,
}

// Prefixes of the public XAudio2 2.8 interfaces. Unused slots are never called.
#[repr(C)]
struct Engine {
    query_and_retain: [usize; 2],
    release: unsafe extern "system" fn(Ptr) -> u32,
    callbacks: [usize; 2],
    source: unsafe extern "system" fn(Ptr, *mut Ptr, *const Format, u32, f32, Ptr, Ptr, Ptr) -> Hr,
    submix: usize,
    master: unsafe extern "system" fn(Ptr, *mut Ptr, u32, u32, u32, *const u16, Ptr, i32) -> Hr,
}
#[repr(C)]
struct Voice {
    controls: [usize; 18],
    destroy: unsafe extern "system" fn(Ptr),
}
#[repr(C)]
struct Source {
    base: Voice,
    start: unsafe extern "system" fn(Ptr, u32, u32) -> Hr,
    stop: unsafe extern "system" fn(Ptr, u32, u32) -> Hr,
    submit: unsafe extern "system" fn(Ptr, *const Buffer, Ptr) -> Hr,
}

fn check(hr: Hr, stage: u32) {
    if hr < 0 {
        // SAFETY: terminate only this probe. The exit code identifies the failed stage.
        unsafe { ExitProcess(stage) }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: there is no unwind or parent process handle.
    unsafe { ExitProcess(99) }
}

#[unsafe(no_mangle)]
pub extern "system" fn start() -> ! {
    static mut SAMPLES: [[i16; 2]; RATE] = [[0; 2]; RATE];
    let mut flag = [0u8; 2];
    let (mut audio, mut master, mut source) = (null_mut(), null_mut(), null_mut());
    // SAFETY: the single startup thread initializes the buffer before submitting
    // it. Audio data outlives both voices, and each vtable is used only after a
    // successful constructor and before its matching release.
    unsafe {
        if GetEnvironmentVariableA(c"HIFI_CURVE_PRIVATE_TEST".as_ptr(), flag.as_mut_ptr(), 2) != 1
            || flag[0] != b'1'
        {
            ExitProcess(2);
        }
        check(CoInitializeEx(null_mut(), 0), 3);
        check(XAudio2Create(&mut audio, 0, 1), 4);
        let engine = &**audio.cast::<*const Engine>();
        // AudioCategory_GameEffects
        check(
            (engine.master)(audio, &mut master, 2, RATE as u32, 0, null(), null_mut(), 6),
            5,
        );
        let pcm = Format {
            tag: 1,
            channels: 2,
            rate: RATE as u32,
            bytes_per_sec: (RATE * 4) as u32,
            align: 4,
            bits: 16,
            extra: 0,
        };
        check(
            (engine.source)(
                audio,
                &mut source,
                &pcm,
                0,
                1.,
                null_mut(),
                null_mut(),
                null_mut(),
            ),
            6,
        );
        let frames = (&raw mut SAMPLES).cast::<[i16; 2]>();
        for n in 0..RATE {
            let angle = core::f64::consts::TAU * n as f64 / RATE as f64;
            frames.add(n).write([
                (819. * sin(angle * 1511.)) as i16,
                (819. * sin(angle * 2357.)) as i16,
            ]);
        }
        let buffer = Buffer {
            flags: 0,
            size: (RATE * 4) as u32,
            samples: frames.cast(),
            begin: 0,
            frames: 0,
            loop_begin: 0,
            loop_frames: RATE as u32,
            repeats: 255,
            context: null_mut(),
        };
        let voice = &**source.cast::<*const Source>();
        check((voice.submit)(source, &buffer, null_mut()), 7);
        check((voice.start)(source, 0, 0), 8);
        for _ in 0..300 {
            Sleep(100);
            if GetFileAttributesA(c"stop.xaudio".as_ptr()) != u32::MAX {
                break;
            }
        }
        check((voice.stop)(source, 0, 0), 9);
        (voice.base.destroy)(source);
        ((**master.cast::<*const Voice>()).destroy)(master);
        (engine.release)(audio);
        CoUninitialize();
        ExitProcess(0)
    }
}
