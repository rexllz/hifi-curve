//! A minimal stereo game mixer for the private routing test.
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use std::{f32::consts::TAU, time::Duration};

struct Mixer {
    t: u32,
}

impl AudioCallback for Mixer {
    type Channel = f32;
    fn callback(&mut self, output: &mut [f32]) {
        for x in output.as_chunks_mut::<2>().0 {
            let phase = TAU * self.t as f32 / 48000.;
            x[0] = 0.025 * (1511. * phase).sin();
            x[1] = 0.025 * (2357. * phase).sin();
            self.t = (self.t + 1) % 48000;
        }
    }
}

pub fn play() -> Result<(), String> {
    if std::env::var("HIFI_CURVE_PRIVATE_TEST").as_deref() != Ok("1") {
        return Err("Use the session test to supply a private audio server.".into());
    }
    let ctx = sdl2::init()?;
    let audio = ctx.audio()?;
    println!(
        "SDL driver {} with {:?} playback devices",
        audio.current_audio_driver(),
        audio.num_audio_playback_devices()
    );
    let spec = AudioSpecDesired {
        freq: Some(48000),
        channels: Some(2),
        samples: Some(256),
    };
    let device = audio.open_playback(None, &spec, |_| Mixer { t: 0 })?;
    println!("SDL audio driver: {}", audio.current_audio_driver());
    device.resume();
    std::thread::sleep(Duration::from_secs(1260));
    Ok(())
}
