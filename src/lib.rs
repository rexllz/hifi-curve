//! Stereo playback DSP. Allocation and filter design are confined to construction.
pub mod eq;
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
pub const EQ_ENV: &str = "HIFI_CURVE_EQ"; // Private controller-to-DSP startup weights.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Profile {
    Balanced = 0,
    Game = 1,
    Reference = 2,
    Air = 3,
    Bypass = 4,
    // Keep the original LADSPA indices for older clients and offline comparisons.
    Eq = 5,
    AirOnly = 6,
    EqAir = 7,
}

impl Profile {
    pub const ALL: [Self; 8] = [
        Self::Balanced,
        Self::Game,
        Self::Reference,
        Self::Air,
        Self::Bypass,
        Self::Eq,
        Self::AirOnly,
        Self::EqAir,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Game => "game",
            Self::Reference => "reference",
            Self::Air => "air",
            Self::Bypass => "bypass",
            Self::Eq => "eq",
            Self::AirOnly => "air-only",
            Self::EqAir => "eq-air",
        }
    }

    pub fn available(self) -> bool {
        !self.uses_air() || cfg!(feature = "neural")
    }

    pub fn uses_air(self) -> bool {
        matches!(self, Self::Air | Self::AirOnly | Self::EqAir)
    }

    fn adaptive(self) -> bool {
        matches!(self, Self::Balanced | Self::Air)
    }

    pub fn effective(self, rate: u32) -> Self {
        if !(32000..=768000).contains(&rate) {
            return Self::Bypass;
        }
        if self.uses_air() && rate != 48000 {
            return match self {
                Self::Air => Self::Balanced,
                Self::EqAir => Self::Eq,
                _ => Self::Bypass,
            };
        }
        self
    }

    /// Algorithmic buffering in stereo frames, independent of host metadata.
    pub fn delay_frames(self, rate: u32) -> usize {
        let profile = self.effective(rate);
        let frames = match profile {
            Self::Balanced | Self::Air | Self::Reference => peak::delay_frames(rate),
            _ => 0,
        };
        #[cfg(feature = "neural")]
        if profile.uses_air() {
            return frames + neural::N;
        }
        frames
    }
}

pub struct Engine {
    profile: Profile,
    rate: u32,
    tone: Tone,
    custom_eq: bool,
    peak: Peak,
    #[cfg(feature = "neural")]
    air: Option<neural::Stream>,
}

impl Engine {
    pub fn new(rate: u32, profile: Profile) -> Self {
        let profile = profile.effective(rate);
        let requested_rate = rate;
        let rate = rate.clamp(32000, 768000);
        Self {
            profile,
            rate: requested_rate,
            tone: Tone::new(rate, profile.adaptive()),
            custom_eq: false,
            peak: Peak::new(rate),
            #[cfg(feature = "neural")]
            air: (rate == 48000).then(neural::Stream::default),
        }
    }

    /// Set the session curve at construction, outside the audio callback.
    pub fn with_eq(mut self, gains: [f64; 5]) -> Self {
        assert!(gains.iter().all(|g| (-4.0..=4.0).contains(g)));
        self.tone.set_fixed(gains);
        self.custom_eq = true;
        self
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
        let profile = profile.effective(self.rate);
        if self.profile != profile {
            self.reset();
            self.tone.set_adaptive(profile.adaptive());
            self.profile = profile;
        }
    }

    #[inline]
    pub fn process(&mut self, input: Stereo) -> Stereo {
        if self.profile == Profile::Bypass {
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
        let x = if self.profile.uses_air() {
            self.air.as_mut().map_or(x, |air| air.push(x))
        } else {
            x
        };
        let wet = if matches!(self.profile, Profile::Reference | Profile::AirOnly)
            || (self.profile == Profile::Game && !self.custom_eq)
        {
            x
        } else {
            self.tone.process(x)
        };
        if matches!(
            self.profile,
            Profile::Game | Profile::Eq | Profile::AirOnly | Profile::EqAir
        ) {
            // Touch only an overflowing stereo frame. No envelope or recovery tail.
            let y = wet;
            let divisor = y[0].abs().max(y[1].abs()).max(1.);
            return y.map(|v| v / divisor);
        }
        self.peak.process(wet)
    }
}
