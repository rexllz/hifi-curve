//! Stereo playback DSP. Allocation and filter design are confined to construction.
#[cfg(feature = "neural")]
pub mod adaptive;
#[cfg(all(target_os = "linux", feature = "neural"))]
mod addition;
#[cfg(feature = "neural")]
mod air_rate;
#[cfg(all(feature = "neural", any(test, target_arch = "wasm32")))]
mod audition;
pub mod eq;
#[cfg(feature = "neural")]
mod film;
pub mod live;
#[cfg(target_os = "linux")]
pub mod live_eq;
#[cfg(target_os = "linux")]
pub mod meter;
#[cfg(feature = "neural")]
pub mod neural;
mod peak;
#[cfg(target_os = "linux")]
mod plugin;
#[cfg(all(feature = "neural", any(test, target_arch = "wasm32")))]
mod preview;
#[cfg(all(feature = "neural", test))]
#[path = "../tests/fixtures/air.rs"]
mod probe;
#[cfg(target_os = "linux")]
mod runtime;
pub mod tone;
use peak::Peak;
pub use peak::factor;
use tone::Tone;

pub type Stereo = [f32; 2];
/// Optional graph requests in order of preference. Never force a device clock.
pub const HIGH_RATES: [u32; 4] = [192000, 176400, 96000, 88200];

#[cfg(feature = "neural")]
fn air_bridge(rate: u32) -> bool {
    rate == 44100 || HIGH_RATES.contains(&rate)
}
// The private PipeWire loader reads latency on activation, before any audio.
// Pass the initial mode separately so no uninitialized control has to be read.
#[cfg(target_os = "linux")]
pub const START_PROFILE: &str = "HIFI_CURVE_INITIAL_PROFILE";
#[cfg(target_os = "linux")]
pub const AIR_BRIDGE_ENV: &str = "HIFI_CURVE_AIR_BRIDGE";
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

    /// Effective processing and graph-frame delay. The alternate Air path
    /// is explicit so existing sessions retain their previous timing.
    pub fn plan(self, rate: u32, multirate: bool) -> (Self, usize) {
        self.plan_for(rate, multirate, false)
    }

    /// Include the second stage only when Air actually runs on this clock.
    /// Both the device monitor and the LADSPA adapter use this plan.
    pub fn plan_for(self, rate: u32, multirate: bool, film: bool) -> (Self, usize) {
        #[cfg(feature = "neural")]
        {
            let extra = if film { film::EXTRA } else { 0 };
            if multirate && matches!(self, Self::EqAir | Self::AirOnly) && air_bridge(rate) {
                return (self, air_rate::delay(rate, neural::N + extra));
            }
            if rate == 48_000 && self.uses_air() {
                return (self, self.delay_frames(rate) + extra);
            }
        }
        #[cfg(not(feature = "neural"))]
        let _ = (multirate, film);
        (self.effective(rate), self.delay_frames(rate))
    }
}

pub struct Engine {
    profile: Profile,
    rate: u32,
    multirate: bool,
    tone: Tone,
    custom_eq: bool,
    peak: Peak,
    #[cfg(target_os = "linux")]
    guard_hit: bool,
    #[cfg(all(target_os = "linux", feature = "neural"))]
    addition: Option<addition::Window>,
    #[cfg(feature = "neural")]
    air: Option<neural::Stream>,
    #[cfg(feature = "neural")]
    bridge: Option<air_rate::Bridge>,
}

impl Engine {
    pub fn new(rate: u32, profile: Profile) -> Self {
        Self::for_graph(rate, profile, false)
    }

    /// An opt-in multirate instance preserves the full-rate dry path.
    pub fn for_graph(rate: u32, profile: Profile, multirate: bool) -> Self {
        let profile = profile.plan(rate, multirate).0;
        let requested_rate = rate;
        let rate = rate.clamp(32000, 768000);
        Self {
            profile,
            rate: requested_rate,
            multirate,
            tone: Tone::new(rate, profile.adaptive()),
            custom_eq: false,
            peak: Peak::new(rate),
            #[cfg(target_os = "linux")]
            guard_hit: false,
            #[cfg(all(target_os = "linux", feature = "neural"))]
            addition: None,
            #[cfg(feature = "neural")]
            air: (rate == 48000 || (multirate && air_bridge(rate))).then(neural::Stream::default),
            #[cfg(feature = "neural")]
            bridge: (multirate && air_bridge(rate)).then(|| air_rate::Bridge::new(rate, neural::N)),
        }
    }

    /// Set the session curve at construction, outside the audio callback.
    pub fn with_eq(mut self, gains: [f64; 5]) -> Self {
        assert!(gains.iter().all(|g| (-4.0..=4.0).contains(g)));
        self.tone.set_fixed(gains);
        self.custom_eq = true;
        self
    }

    /// Crossfade between fixed session curves over one 20 ms control
    /// period without touching any filters, delay lines or the Air meter.
    /// Rejected changes leave the previous curve or transition intact.
    #[cfg(target_os = "linux")]
    pub fn retune(&mut self, gains: [f64; 5]) -> bool {
        if !matches!(self.profile, Profile::Eq | Profile::EqAir)
            || !gains.iter().all(|g| (-4.0..=4.0).contains(g))
        {
            return false;
        }
        self.tone.retune(gains);
        true
    }

    /// Select the adaptive renderer during construction. Old Air sessions
    /// retain their original gate and weights. Both paths have the same delay.
    #[cfg(feature = "neural")]
    pub fn with_adaptive(self, network: std::sync::Arc<adaptive::Network>) -> Self {
        self.with_renderer(|| neural::Stream::adaptive(network))
    }

    /// Use the original Classic weights with desktop route checks and metering.
    /// Until a route is supplied, only the delayed input and optional EQ play.
    #[cfg(feature = "neural")]
    pub fn with_routed_classic(self) -> Self {
        self.with_renderer(neural::Stream::managed_classic)
    }

    /// Opt into the two-stage listening trial. Adds 4096 model frames.
    /// Configure this before playback and explicitly supply the live route.
    #[cfg(feature = "neural")]
    pub fn with_film(self) -> Self {
        self.with_renderer(|| neural::Stream::film(None))
    }

    #[cfg(feature = "neural")]
    fn with_renderer(mut self, build: impl FnOnce() -> neural::Stream) -> Self {
        if let Some(current) = &mut self.air {
            let next = build();
            if let Some(bridge) = &mut self.bridge {
                if current.latency() != next.latency() {
                    *bridge = air_rate::Bridge::new(self.rate, next.latency());
                }
                bridge.adaptive = next.is_adaptive();
            }
            *current = next;
        }
        self
    }

    #[cfg(feature = "neural")]
    pub fn set_route(&mut self, route: live::Route) {
        if self.air.as_ref().and_then(neural::Stream::route) != Some(route) {
            self.change_route(route);
        }
    }

    #[cfg(feature = "neural")]
    pub(crate) fn change_route(&mut self, route: live::Route) {
        #[cfg(target_os = "linux")]
        self.reset_addition(Some(route));
        if let Some(air) = &mut self.air {
            air.change_route(route);
        }
        if let Some(bridge) = &mut self.bridge {
            bridge.clear_residual();
        }
    }

    #[cfg(all(target_os = "linux", feature = "neural"))]
    fn reset_addition(&mut self, route: Option<live::Route>) {
        self.addition = (self.profile.uses_air() && route.is_some_and(|r| r.hold().is_none()))
            .then(|| addition::Window::new(self.rate, self.latency()));
    }

    #[cfg(feature = "neural")]
    pub fn report(&self) -> Option<live::Report> {
        if self.profile.uses_air() {
            self.air.as_ref()?.report()
        } else {
            None
        }
    }

    pub fn latency(&self) -> usize {
        #[cfg(feature = "neural")]
        let film = self.air.as_ref().is_some_and(neural::Stream::is_film);
        #[cfg(not(feature = "neural"))]
        let film = false;
        self.profile.plan_for(self.rate, self.multirate, film).1
    }

    pub fn adjustment(&self) -> [f64; 5] {
        self.tone.adjustment()
    }

    pub fn reset(&mut self) {
        self.peak.reset();
        #[cfg(target_os = "linux")]
        {
            self.guard_hit = false;
        }
        self.tone.reset();
        #[cfg(all(target_os = "linux", feature = "neural"))]
        self.reset_addition(self.air.as_ref().and_then(neural::Stream::route));
        #[cfg(feature = "neural")]
        if let Some(air) = &mut self.air {
            air.reset();
        }
        #[cfg(feature = "neural")]
        if let Some(bridge) = &mut self.bridge {
            bridge.reset();
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn set_profile(&mut self, profile: Profile) {
        let profile = profile.plan(self.rate, self.multirate).0;
        if self.profile != profile {
            self.profile = profile;
            self.tone.set_adaptive(profile.adaptive());
            self.reset();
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
            match (&mut self.air, &mut self.bridge) {
                (Some(air), Some(bridge)) => {
                    let output = bridge.push(x, |v| air.push_residual(v));
                    #[cfg(target_os = "linux")]
                    if let Some(level) = &mut self.addition {
                        level.observe(bridge.current_dry(), output);
                    }
                    output
                }
                (Some(air), None) => {
                    #[cfg(target_os = "linux")]
                    let dry = air.next_dry();
                    let output = air.push(x);
                    #[cfg(target_os = "linux")]
                    if let Some(level) = &mut self.addition {
                        level.observe(dry, output);
                    }
                    output
                }
                _ => x,
            }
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
            #[cfg(target_os = "linux")]
            if divisor > 1. {
                self.guard_hit = true;
            }
            return y.map(|v| v / divisor);
        }
        self.peak.process(wet)
    }
}
