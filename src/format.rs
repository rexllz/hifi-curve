//! Read raw PCM capabilities from SPA rather than guessing from a device name.
use pipewire::spa::{
    param::format::{FormatProperties as Key, MediaSubtype, MediaType},
    pod::{ChoiceValue, Pod, Value, ValueArray, deserialize::PodDeserializer},
    sys::{SPA_AUDIO_CHANNEL_FL, SPA_AUDIO_CHANNEL_FR},
    utils::{Choice, ChoiceEnum},
};

// Canonical SPA layout names for the negotiated format. Do not
// interpret sample storage as the precision of the encoded original.
fn pcm_name(code: u32) -> Option<&'static str> {
    use pipewire::spa::sys::*;
    Some(match code {
        SPA_AUDIO_FORMAT_S8 => "S8",
        SPA_AUDIO_FORMAT_U8 => "U8",
        SPA_AUDIO_FORMAT_S16_LE => "S16LE",
        SPA_AUDIO_FORMAT_S16_BE => "S16BE",
        SPA_AUDIO_FORMAT_U16_LE => "U16LE",
        SPA_AUDIO_FORMAT_U16_BE => "U16BE",
        SPA_AUDIO_FORMAT_S24_32_LE => "S24_32LE",
        SPA_AUDIO_FORMAT_S24_32_BE => "S24_32BE",
        SPA_AUDIO_FORMAT_U24_32_LE => "U24_32LE",
        SPA_AUDIO_FORMAT_U24_32_BE => "U24_32BE",
        SPA_AUDIO_FORMAT_S32_LE => "S32LE",
        SPA_AUDIO_FORMAT_S32_BE => "S32BE",
        SPA_AUDIO_FORMAT_U32_LE => "U32LE",
        SPA_AUDIO_FORMAT_U32_BE => "U32BE",
        SPA_AUDIO_FORMAT_S24_LE => "S24LE",
        SPA_AUDIO_FORMAT_S24_BE => "S24BE",
        SPA_AUDIO_FORMAT_U24_LE => "U24LE",
        SPA_AUDIO_FORMAT_U24_BE => "U24BE",
        SPA_AUDIO_FORMAT_S20_LE => "S20LE",
        SPA_AUDIO_FORMAT_S20_BE => "S20BE",
        SPA_AUDIO_FORMAT_U20_LE => "U20LE",
        SPA_AUDIO_FORMAT_U20_BE => "U20BE",
        SPA_AUDIO_FORMAT_S18_LE => "S18LE",
        SPA_AUDIO_FORMAT_S18_BE => "S18BE",
        SPA_AUDIO_FORMAT_U18_LE => "U18LE",
        SPA_AUDIO_FORMAT_U18_BE => "U18BE",
        SPA_AUDIO_FORMAT_F32_LE => "F32LE",
        SPA_AUDIO_FORMAT_F32_BE => "F32BE",
        SPA_AUDIO_FORMAT_F64_LE => "F64LE",
        SPA_AUDIO_FORMAT_F64_BE => "F64BE",
        SPA_AUDIO_FORMAT_ULAW => "ULAW",
        SPA_AUDIO_FORMAT_ALAW => "ALAW",
        SPA_AUDIO_FORMAT_U8P => "U8P",
        SPA_AUDIO_FORMAT_S16P => "S16P",
        SPA_AUDIO_FORMAT_S24_32P => "S24_32P",
        SPA_AUDIO_FORMAT_S32P => "S32P",
        SPA_AUDIO_FORMAT_S24P => "S24P",
        SPA_AUDIO_FORMAT_F32P => "F32P",
        SPA_AUDIO_FORMAT_F64P => "F64P",
        SPA_AUDIO_FORMAT_S8P => "S8P",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Pcm {
    pub sample: Option<&'static str>,
    pub channels: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Format {
    sample: Option<&'static str>,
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
        use pipewire::spa::param::{audio::AudioInfoRaw, format_utils};
        if let Ok((MediaType::Audio, MediaSubtype::Raw)) = format_utils::parse_format(pod) {
            let mut raw = AudioInfoRaw::new();
            if raw.parse(pod).is_ok() {
                let positions = raw.position();
                let pos = positions.get(..raw.channels() as usize)?;
                return Some(Self {
                    sample: pcm_name(raw.format().as_raw()),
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
        let mut audio = false;
        let mut raw = false;
        for prop in object.properties {
            if prop.key == Key::MediaType.0 {
                audio = matches!(prop.value,
                  Value::Id(id) | Value::Choice(ChoiceValue::Id(Choice(_,ChoiceEnum::None(id))))
                  if id.0 == MediaType::Audio.as_raw());
            } else if prop.key == Key::MediaSubtype.0 {
                // Clients may keep a fixed choice wrapper after negotiation.
                raw = matches!(prop.value,
                  Value::Id(id) | Value::Choice(ChoiceValue::Id(Choice(_,ChoiceEnum::None(id))))
                  if id.0 == MediaSubtype::Raw.as_raw());
            } else if prop.key == Key::AudioFormat.0 {
                if let Value::Id(id)
                | Value::Choice(ChoiceValue::Id(Choice(_, ChoiceEnum::None(id)))) = prop.value
                {
                    format.sample = pcm_name(id.0);
                }
            } else if prop.key == Key::AudioRate.0 {
                format.rate = Some(prop.value);
            } else if prop.key == Key::AudioChannels.0 {
                format.channels = Some(prop.value);
            } else if prop.key == Key::AudioPosition.0
                && let Value::ValueArray(ValueArray::Id(ids)) = prop.value
            {
                format.position = ids
                    .iter()
                    .any(|id| id.0 != 0)
                    .then(|| ids.into_iter().map(|id| id.0).collect());
            }
        }
        (audio && raw).then_some(format)
    }
    pub fn pcm(&self) -> Pcm {
        let channels = match self.channels.as_ref() {
            Some(
                Value::Int(n) | Value::Choice(ChoiceValue::Int(Choice(_, ChoiceEnum::None(n)))),
            ) if *n > 0 => Some(*n as u32),
            _ => None,
        };
        Pcm {
            sample: self.sample,
            channels,
        }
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
            sample: Some("F32LE"),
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
    fn only_raw_audio_uses_pcm_fields_and_zero_positions_are_unspecified() {
        use pipewire::spa::{
            param::format::MediaType,
            pod::{Object, Property, serialize::PodSerializer},
            sys::{SPA_PARAM_Format, SPA_TYPE_OBJECT_Format},
            utils::Id,
        };
        let pod = |media: MediaType, positions: [u32; 2]| {
            let object = Value::Object(Object {
                type_: SPA_TYPE_OBJECT_Format,
                id: SPA_PARAM_Format,
                properties: vec![
                    Property::new(Key::MediaType.0, Value::Id(Id(media.as_raw()))),
                    Property::new(
                        Key::MediaSubtype.0,
                        Value::Id(Id(MediaSubtype::Raw.as_raw())),
                    ),
                    Property::new(Key::AudioChannels.0, Value::Int(2)),
                    Property::new(
                        Key::AudioPosition.0,
                        Value::ValueArray(ValueArray::Id(positions.map(Id).to_vec())),
                    ),
                ],
            });
            PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &object)
                .unwrap()
                .0
                .into_inner()
        };
        for parse in [Format::parse, Format::negotiated] {
            let video = pod(MediaType::Video, [0, 0]);
            assert!(parse(Pod::from_bytes(&video).unwrap()).is_none());
            let audio = pod(MediaType::Audio, [0, 0]);
            assert!(parse(Pod::from_bytes(&audio).unwrap()).unwrap().is_stereo());
            let partial = pod(MediaType::Audio, [SPA_AUDIO_CHANNEL_FR, 0]);
            assert!(
                parse(Pod::from_bytes(&partial).unwrap())
                    .unwrap()
                    .incompatible()
            );
        }
    }

    #[test]
    fn sample_storage_and_current_channels_ignore_unknown_or_offered_choices() {
        use pipewire::spa::sys::{SPA_AUDIO_FORMAT_F32P, SPA_AUDIO_FORMAT_S24_32_BE};
        assert_eq!(pcm_name(SPA_AUDIO_FORMAT_F32P), Some("F32P"));
        assert_eq!(pcm_name(SPA_AUDIO_FORMAT_S24_32_BE), Some("S24_32BE"));
        assert_eq!(pcm_name(0xf0000011), None);
        let mut f = Format::default();
        assert_eq!(f.pcm(), Pcm::default());
        f.channels = Some(Value::Choice(ChoiceValue::Int(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Enum {
                default: 2,
                alternatives: vec![1, 2, 6],
            },
        ))));
        assert!(f.pcm().channels.is_none());
        f.channels = Some(Value::Int(1));
        assert_eq!(f.pcm().channels, Some(1));
    }
    #[test]
    fn rates_handle_ranges_holes_and_channel_counts() {
        let rate = |value| {
            Some(Value::Choice(ChoiceValue::Int(Choice(
                ChoiceFlags::empty(),
                value,
            ))))
        };
        let mut fmt = Format {
            sample: None,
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
