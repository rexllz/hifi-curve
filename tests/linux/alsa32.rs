//! Optional i686 client for the private session example. Compile separately
//! to test the system's 32-bit libasound and PipeWire PCM plugin.
use std::{
    env,
    f64::consts::TAU,
    ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void},
    ptr,
};

type Pcm = *mut c_void;
const RATE: usize = 44_100;
const _: () = assert!(size_of::<usize>() == 4);

#[link(name = "asound")]
unsafe extern "C" {
    fn snd_pcm_open(p: *mut Pcm, name: *const c_char, stream: c_int, mode: c_int) -> c_int;
    fn snd_pcm_format_value(name: *const c_char) -> c_int;
    fn snd_pcm_set_params(
        p: Pcm,
        format: c_int,
        access: c_int,
        channels: c_uint,
        rate: c_uint,
        resample: c_int,
        latency_us: c_uint,
    ) -> c_int;
    fn snd_pcm_writei(p: Pcm, buffer: *const c_void, frames: c_ulong) -> c_long;
    fn snd_pcm_recover(p: Pcm, err: c_int, silent: c_int) -> c_int;
    fn snd_pcm_close(p: Pcm) -> c_int;
}

fn main() {
    // Never open a normal ALSA default from this fixture.
    let dir = env::current_dir().unwrap();
    assert_eq!(env::var("HIFI_CURVE_PRIVATE_TEST").as_deref(), Ok("1"));
    assert_eq!(
        env::var_os("ALSA_CONFIG_PATH").as_deref(),
        Some(dir.join("alsa.conf").as_os_str())
    );
    assert_eq!(
        env::var_os("PIPEWIRE_RUNTIME_DIR").as_deref(),
        Some(dir.as_os_str())
    );
    let audio: Vec<[i16; 2]> = (0..RATE)
        .map(|t| {
            [1511., 2357.].map(|hz| {
                (0.025 * 32767. * (TAU * hz * t as f64 / RATE as f64).sin()).round() as i16
            })
        })
        .collect();
    // ALSA's snd_pcm_stream_t and snd_pcm_access_t values in pcm.h.
    const PLAYBACK: c_int = 0;
    const INTERLEAVED: c_int = 3;
    let mut p = ptr::null_mut();
    // SAFETY: C string literals remain valid. The stream is used only
    // after a successful open. Audio holds signed interleaved stereo
    // samples for every frame submitted, including short writes.
    unsafe {
        assert_eq!(snd_pcm_open(&mut p, c"default".as_ptr(), PLAYBACK, 0), 0);
        let format = snd_pcm_format_value(c"S16_LE".as_ptr());
        assert!(format >= 0);
        assert_eq!(
            snd_pcm_set_params(p, format, INTERLEAVED, 2, RATE as c_uint, 1, 60_000),
            0
        );
        let mut frames = 0;
        let mut retries = 0;
        while frames < 20 * RATE && !dir.join("stop.alsa32").exists() {
            let offset = frames % RATE;
            let count = (RATE - offset).min(1024);
            let n = snd_pcm_writei(p, audio[offset..].as_ptr().cast(), count as c_ulong);
            // ALSA handles EINTR, underruns and suspension. Retry the same
            // samples and bound consecutive failures on a broken stream.
            if n < 0 && retries < 4 && snd_pcm_recover(p, n as c_int, 1) == 0 {
                retries += 1;
                continue;
            }
            assert!(
                n > 0 && n <= count as c_long,
                "32-bit ALSA write failed ({n})"
            );
            retries = 0;
            frames += n as usize;
        }
        assert_eq!(snd_pcm_close(p), 0);
    }
    assert!(dir.join("stop.alsa32").exists(), "i686 test timed out");
}
