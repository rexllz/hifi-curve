//! Read raw PCM capabilities from SPA rather than guessing from a device name.
use pipewire::spa::{
    param::format::{FormatProperties as Key, MediaSubtype},
    pod::{ChoiceValue, Pod, Value, ValueArray, deserialize::PodDeserializer},
    sys::{SPA_AUDIO_CHANNEL_FL, SPA_AUDIO_CHANNEL_FR},
    utils::{Choice, ChoiceEnum},
};

#[derive(Clone, Debug, Default)]
pub struct Format {
    rate: Option<Value>,
    channels: Option<Value>,
    position: Option<Vec<u32>>,
}

/// The SPA process-latency "rate" field counts frames, not hertz. Read just
/// this component for the sample-based delay published by the LADSPA module.
pub fn process_frames(pod: &Pod) -> Option<u32> {
    let (_, Value::Object(object)) =
        PodDeserializer::deserialize_from::<Value>(pod.as_bytes()).ok()?
    else {
        return None;
    };
    object.properties.into_iter().find_map(|prop| {
        if prop.key == pipewire::spa::sys::SPA_PARAM_PROCESS_LATENCY_rate
            && let Value::Int(n) = prop.value
        {
            return u32::try_from(n).ok();
        }
        None
    })
}

impl Format {
    // The protocol permits a choice around a channel-position array, which
    // the general Value deserializer cannot always represent. For a negotiated
    // raw format let SPA read the fixed fields directly.
    pub fn negotiated(pod: &Pod) -> Option<Self> {
        use pipewire::spa::param::{audio::AudioInfoRaw, format::MediaType, format_utils};
        if let Ok((MediaType::Audio, MediaSubtype::Raw)) = format_utils::parse_format(pod) {
            let mut raw = AudioInfoRaw::new();
            if raw.parse(pod).is_ok() {
                let positions = raw.position();
                let pos = positions.get(..raw.channels() as usize)?;
                return Some(Self {
                    rate: i32::try_from(raw.rate()).ok().map(Value::Int),
                    channels: (raw.channels() > 0).then_some(Value::Int(raw.channels() as i32)),
                    position: pos.iter().any(|&v| v != 0).then(|| pos.to_vec()),
                });
            }
        }
        Self::parse(pod)
    }
    pub fn incompatible(&self) -> bool {
        (self.channels.is_some() && !self.is_stereo()) || !self.front_pair()
    }
    pub fn parse(pod: &Pod) -> Option<Self> {
        let (_, Value::Object(object)) =
            PodDeserializer::deserialize_from::<Value>(pod.as_bytes()).ok()?
        else {
            return None;
        };
        let mut format = Self::default();
        let mut raw = false;
        for prop in object.properties {
            if prop.key == Key::MediaSubtype.0 {
                // Clients may keep a fixed choice wrapper after negotiation.
                raw = matches!(prop.value,
                  Value::Id(id) | Value::Choice(ChoiceValue::Id(Choice(_,ChoiceEnum::None(id))))
                  if id.0 == MediaSubtype::Raw.as_raw());
            } else if prop.key == Key::AudioRate.0 {
                format.rate = Some(prop.value);
            } else if prop.key == Key::AudioChannels.0 {
                format.channels = Some(prop.value);
            } else if prop.key == Key::AudioPosition.0
                && let Value::ValueArray(ValueArray::Id(ids)) = prop.value
            {
                format.position = Some(ids.into_iter().map(|id| id.0).collect());
            }
        }
        raw.then_some(format)
    }
    pub fn current(&self) -> Option<u32> {
        match &self.rate {
            Some(
                Value::Int(v) | Value::Choice(ChoiceValue::Int(Choice(_, ChoiceEnum::None(v)))),
            ) if *v > 0 => Some(*v as u32),
            _ => None,
        }
    }
    pub fn is_stereo(&self) -> bool {
        let two = self.channels.as_ref().is_some_and(exact_two);
        if !two {
            return false;
        }
        self.front_pair()
    }
    fn front_pair(&self) -> bool {
        match self.position.as_deref() {
            Some([a, b]) => {
                (*a == SPA_AUDIO_CHANNEL_FL && *b == SPA_AUDIO_CHANNEL_FR)
                    || (*a == SPA_AUDIO_CHANNEL_FR && *b == SPA_AUDIO_CHANNEL_FL)
            }
            Some(_) => false,
            None => true,
        }
    }
    pub fn supports(&self, rate: u32) -> bool {
        self.front_pair()
            && self.rate.as_ref().is_some_and(|r| permits(r, rate as i32))
            && self.channels.as_ref().is_none_or(|v| permits(v, 2))
    }
    #[cfg(test)]
    pub fn stereo_for_test() -> Self {
        Self {
            rate: Some(Value::Int(48000)),
            channels: Some(Value::Int(2)),
            position: Some(vec![SPA_AUDIO_CHANNEL_FL, SPA_AUDIO_CHANNEL_FR]),
        }
    }
}

fn exact_two(value: &Value) -> bool {
    matches!(
        value,
        Value::Int(2) | Value::Choice(ChoiceValue::Int(Choice(_, ChoiceEnum::None(2))))
    )
}

fn permits(value: &Value, v: i32) -> bool {
    match value {
        Value::Int(x) => *x == v,
        Value::Choice(ChoiceValue::Int(c)) => match &c.1 {
            ChoiceEnum::None(n) => *n == v,
            ChoiceEnum::Enum {
                default,
                alternatives,
            } => *default == v || alternatives.contains(&v),
            ChoiceEnum::Range { min, max, .. } => (*min..=*max).contains(&v),
            ChoiceEnum::Step { min, max, step, .. } => {
                (*min..=*max).contains(&v)
                    && *step > 0
                    && (i64::from(v) - i64::from(*min)) % i64::from(*step) == 0
            }
            ChoiceEnum::Flags { .. } => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipewire::spa::utils::{Choice, ChoiceFlags};
    #[test]
    fn rates_handle_ranges_holes_and_channel_counts() {
        let rate = |value| {
            Some(Value::Choice(ChoiceValue::Int(Choice(
                ChoiceFlags::empty(),
                value,
            ))))
        };
        let mut fmt = Format {
            rate: rate(ChoiceEnum::Range {
                default: 48000,
                min: 44100,
                max: 48000,
            }),
            channels: Some(Value::Int(2)),
            position: None,
        };
        assert!(fmt.supports(44100));
        assert!(!fmt.supports(192000));
        assert!(fmt.is_stereo());
        fmt.position = Some(vec![SPA_AUDIO_CHANNEL_FL, SPA_AUDIO_CHANNEL_FR]);
        assert!(fmt.is_stereo());
        fmt.position = Some(vec![SPA_AUDIO_CHANNEL_FR, SPA_AUDIO_CHANNEL_FL]);
        assert!(fmt.is_stereo());
        fmt.position = Some(vec![0x1000, 0x1001]);
        assert!(!fmt.is_stereo());
        assert!(!fmt.supports(44100));
        fmt.position = None;
        fmt.rate = rate(ChoiceEnum::None(44100));
        assert_eq!(fmt.current(), Some(44100));
        fmt.rate = rate(ChoiceEnum::Enum {
            default: 48000,
            alternatives: vec![44100, 96000, 192000],
        });
        assert!(!fmt.supports(176400));
        assert!(fmt.supports(192000));
        fmt.channels = Some(Value::Int(6));
        assert!(!fmt.supports(192000));
        assert!(!fmt.is_stereo());
    }
}
