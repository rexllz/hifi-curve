//! All fixture I/O is in memory on the PipeWire real-time thread.
//! Disk I/O, stream setup and completion are on the main thread.
use crate::{Result, ensure};
use pipewire as pw;
use pw::{properties::properties, spa, stream::StreamFlags};
use std::{
    env, fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
pub fn worker(play: bool, rate: u32, block: usize) -> Result<()> {
    let cwd = env::current_dir()?;
    ensure(
        env::var("HIFI_CURVE_PRIVATE_TEST").as_deref() == Ok("1")
            && env::var_os("PIPEWIRE_RUNTIME_DIR").as_deref() == Some(cwd.as_os_str())
            && cwd.join("test.conf").is_file(),
        "requires the private test server",
    )?;
    let bytes = if play {
        fs::read("stimulus.pcm")?
    } else {
        Vec::new()
    };
    let src_len = bytes.len();
    let len = if play { 0 } else { rate as usize * 4 * 5 };
    let store = Arc::new((0..len).map(|_| AtomicU32::new(0)).collect::<Vec<_>>());
    let out = Arc::clone(&store);
    let count = Arc::new(AtomicUsize::new(0));
    let written = Arc::clone(&count);
    pw::init();
    let ml = pw::main_loop::MainLoopRc::new(None)?;
    let ctx = pw::context::ContextRc::new(&ml, None)?;
    let core = ctx.connect_rc(None)?;
    let latency = format!("{block}/{rate}");
    let name = if play { "test.input" } else { "test.taps" };
    let channels = if play { 2 } else { 4 };
    let props = properties! {
        "node.name"=>name,
        "media.type"=>"Audio",
        "media.category"=>if play{"Playback"}else{"Capture"},
        "audio.channels"=>if play{"2"}else{"4"},
        "node.latency"=>latency.as_str(),
        "node.autoconnect"=>"false",
        "adapter.auto-port-config"=>"{ mode = dsp position = preserve }",
    };
    let stream = pw::stream::StreamBox::new(&core, "private signal test", props)?;
    let _handle = stream
        .add_local_listener_with_user_data(0usize)
        .process(move |s, cursor| {
            let Some(mut item) = s.dequeue_buffer() else {
                return;
            };
            let Some(data) = item.datas_mut().first_mut() else {
                return;
            };
            if play {
                let Some(buf) = data.data() else { return };
                let size = buf.len().min(block * 8);
                let n = size.min(bytes.len() - *cursor);
                buf[..n].copy_from_slice(&bytes[*cursor..*cursor + n]);
                buf[n..size].fill(0);
                *cursor += n;
                let c = data.chunk_mut();
                *c.offset_mut() = 0;
                *c.stride_mut() = 8;
                *c.size_mut() = size as u32;
            } else {
                let offset = data.chunk().offset() as usize;
                let size = data.chunk().size() as usize;
                let Some(buf) = data.data() else { return };
                let Some(pcm) = buf.get(offset..offset.saturating_add(size)) else {
                    return;
                };
                for (dst, v) in out[*cursor..].iter().zip(pcm.as_chunks::<4>().0) {
                    dst.store(u32::from_le_bytes(*v), Ordering::Relaxed);
                    *cursor += 1;
                }
            }
            written.store(*cursor, Ordering::Release);
        })
        .register()?;
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(rate);
    info.set_channels(channels);
    let mut pos = [0; spa::param::audio::MAX_CHANNELS];
    let names = [
        spa::sys::SPA_AUDIO_CHANNEL_FL,
        spa::sys::SPA_AUDIO_CHANNEL_FR,
        spa::sys::SPA_AUDIO_CHANNEL_RL,
        spa::sys::SPA_AUDIO_CHANNEL_RR,
    ];
    pos[..channels as usize].copy_from_slice(&names[..channels as usize]);
    info.set_position(pos);
    let params = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        }),
    )
    .map_err(|_| "format")?
    .0
    .into_inner();
    let dir = if play {
        spa::utils::Direction::Output
    } else {
        spa::utils::Direction::Input
    };
    stream.connect(
        dir,
        None,
        StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
        &mut [spa::pod::Pod::from_bytes(&params).ok_or("pod")?],
    )?;
    let t = Instant::now();
    loop {
        ml.loop_()
            .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(35)));
        let n = count.load(Ordering::Acquire);
        if play && n >= src_len {
            break;
        }
        if !play && Path::new("finish-capture").exists() {
            let buf: Vec<_> = store[..n]
                .iter()
                .flat_map(|v| v.load(Ordering::Relaxed).to_le_bytes())
                .collect();
            fs::write("stereo-taps.pcm", buf)?;
            break;
        }
        ensure(
            t.elapsed() < Duration::from_secs(12),
            "private worker timeout",
        )?;
    }
    Ok(())
}
