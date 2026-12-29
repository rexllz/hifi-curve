//! Stereo playback DSP. Allocation and filter design are confined to construction.
#[cfg(feature = "neural")]
pub mod neural;
mod peak;
#[cfg(target_os = "linux")]
mod plugin;
#[cfg(target_arch = "wasm32")]
mod preview;
pub mod tone;
use peak::Peak;
pub use peak::factor;
use tone::Tone;

pub type Stereo = [f32; 2];
// The private PipeWire loader reads latency on activation, before any audio.
// Pass the initial mode separately so no uninitialized control has to be read.
#[cfg(target_os = "linux")]
pub const START_PROFILE: &str = "HIFI_CURVE_INITIAL_PROFILE";
pub const HEADROOM: f32 = 0.7943282; // -2 dB ahead of the oversampled detector.
// Game cannot see future peaks. Keep a further 3 dB of fixed stereo headroom.
pub const GAME_HEADROOM: f32 = 0.56234133; // -5 dB

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Profile {
    Balanced = 0,
    Game = 1,
    Reference = 2,
    Air = 3,
    Bypass = 4,
}

impl Profile {
    pub const ALL: [Self; 5] = [
        Self::Balanced,
        Self::Game,
        Self::Reference,
        Self::Air,
        Self::Bypass,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Game => "game",
            Self::Reference => "reference",
            Self::Air => "air",
            Self::Bypass => "bypass",
        }
    }

    pub fn available(self) -> bool {
        self != Self::Air || cfg!(feature = "neural")
    }

    /// Algorithmic buffering in stereo frames, independent of host metadata.
    pub fn delay_frames(self, rate: u32) -> usize {
        if !(32000..=768000).contains(&rate) || matches!(self, Self::Game | Self::Bypass) {
            return 0;
        }
        #[cfg(feature = "neural")]
        if self == Self::Air && rate == 48000 {
            return peak::delay_frames(rate) + neural::N;
        }
        peak::delay_frames(rate)
    }
}

pub struct Engine {
    profile: Profile,
    rate: u32,
    supported: bool,
    tone: Tone,
    peak: Peak,
    #[cfg(feature = "neural")]
    air: Option<neural::Stream>,
}

impl Engine {
    pub fn new(rate: u32, profile: Profile) -> Self {
        let supported = (32000..=768000).contains(&rate);
        let requested_rate = rate;
        let rate = rate.clamp(32000, 768000);
        Self {
            profile,
            rate: requested_rate,
            supported,
            tone: Tone::new(rate, profile != Profile::Game),
            peak: Peak::new(rate),
            #[cfg(feature = "neural")]
            air: (rate == 48000).then(neural::Stream::default),
        }
    }

    pub fn latency(&self) -> usize {
        self.profile.delay_frames(self.rate)
    }

    pub fn adjustment(&self) -> [f64; 5] {
        self.tone.adjustment()
    }

    pub fn reset(&mut self) {
        self.peak.reset();
        self.tone.reset();
        #[cfg(feature = "neural")]
        if let Some(air) = &mut self.air {
            air.reset();
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn set_profile(&mut self, profile: Profile) {
        if self.profile != profile {
            self.reset();
            self.tone.set_adaptive(profile != Profile::Game);
            self.profile = profile;
        }
    }

    #[inline]
    pub fn process(&mut self, input: Stereo) -> Stereo {
        if self.profile == Profile::Bypass || !self.supported {
            return input;
        }
        // Contain invalid samples before they can poison recursive state.
        let x = input.map(|v| {
            if v.is_finite() {
                v.clamp(-16., 16.)
            } else {
                0.
            }
        });
        #[cfg(feature = "neural")]
        let x = if self.profile == Profile::Air {
            self.air.as_mut().map_or(x, |air| air.push(x))
        } else {
            x
        };
        let wet = if self.profile == Profile::Reference {
            x
        } else {
            self.tone.process(x)
        };
        if self.profile == Profile::Game {
            // No lookahead or channel-dependent limiter on the game path.
            let y = wet.map(|v| v * GAME_HEADROOM);
            let divisor = y[0].abs().max(y[1].abs()).max(1.);
            return y.map(|v| v / divisor);
        }
        self.peak.process(wet.map(|v| v * HEADROOM))
    }
}
