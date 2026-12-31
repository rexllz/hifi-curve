//! Small, anonymous snapshots shared by the host, audio processor and status UI.
//! A rate describes the PCM format exposed to PipeWire, never the source codec.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Route {
    pub device_hz: Option<u32>,
    pub source_hz: Option<u32>,
    pub streams: u8,
    pub wireless: bool,
}

impl Route {
    /// Keep some transition space below device Nyquist. The conservative
    /// wireless cap is a policy, not a claim about a negotiated radio codec.
    pub fn ceiling_hz(self) -> u32 {
        let limit = if self.wireless { 18_000 } else { 20_000 };
        self.device_hz
            .map(|hz| (hz / 100 * 46 / 1000) * 1000)
            .unwrap_or(limit)
            .min(limit)
    }

    /// One atomic snapshot. Preserve unusual PCM formats such as 22,050 Hz
    /// exactly. Two 24-bit rate fields cover the full supported clock range.
    pub fn encode(self) -> u64 {
        let rate = |r: Option<u32>| u64::from(r.unwrap_or(0).min(0xff_ffff));
        rate(self.device_hz)
            | (rate(self.source_hz) << 24)
            | (u64::from(self.streams) << 48)
            | (u64::from(self.wireless) << 56)
    }
    pub fn decode(value: u64) -> Self {
        let rate = |v: u64| ((v & 0xff_ffff) != 0).then_some((v & 0xff_ffff) as u32);
        Self {
            device_hz: rate(value),
            source_hz: rate(value >> 24),
            streams: (value >> 48) as u8,
            wireless: (value >> 56) & 1 != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    #[default]
    Quiet,
    NoGap,
    Uncertain,
    DeviceLimit,
    Extending,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::NoGap => "no-gap",
            Self::Uncertain => "uncertain",
            Self::DeviceLimit => "device-limit",
            Self::Extending => "extending",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    pub edge_hz: Option<u32>,
    pub ceiling_hz: u32,
    /// Fraction of recent analysis hops which added a residual.
    pub activity_percent: u8,
}

impl Report {
    pub fn encode(self) -> u32 {
        (self.state as u32)
            | ((self.edge_hz.unwrap_or(0) / 100).min(255) << 4)
            | ((self.ceiling_hz / 100).min(255) << 12)
            | (u32::from(self.activity_percent.min(100)) << 20)
    }
    pub fn decode(value: u32) -> Option<Self> {
        let state = match value & 15 {
            0 => State::Quiet,
            1 => State::NoGap,
            2 => State::Uncertain,
            3 => State::DeviceLimit,
            4 => State::Extending,
            _ => return None,
        };
        let edge = ((value >> 4) & 255) * 100;
        let ceiling_hz = ((value >> 12) & 255) * 100;
        let activity = value >> 20;
        if activity > 100 || ceiling_hz > 20_000 || edge > 20_000 {
            return None;
        }
        Some(Self {
            state,
            edge_hz: (edge > 0).then_some(edge),
            ceiling_hz,
            activity_percent: activity as u8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_and_report_round_trips() {
        for (rate, cap) in [
            (None, 20000),
            (Some(16000), 7000),
            (Some(22050), 10000),
            (Some(32000), 14000),
            (Some(44100), 20000),
            (Some(192000), 20000),
            (Some(768000), 20000),
        ] {
            for wireless in [true, false] {
                let r = Route {
                    device_hz: rate,
                    source_hz: Some(11025),
                    streams: 255,
                    wireless,
                };
                assert_eq!(Route::decode(r.encode()), r);
                assert_eq!(r.ceiling_hz(), if wireless { cap.min(18000) } else { cap });
            }
        }
        let report = Report {
            state: State::Extending,
            edge_hz: Some(12400),
            ceiling_hz: 20000,
            activity_percent: 68,
        };
        assert_eq!(Report::decode(report.encode()), Some(report));
        assert_eq!(Report::decode(u32::MAX), None);
    }
}
