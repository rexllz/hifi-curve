//! Event-driven playback discovery. No application names, media titles, hardware
//! identifiers, microphone streams or samples are retained by the controller.
use crate::{
    Result,
    format::Format,
    host::{Host, Worker},
};
use hifi_curve::Profile;
use pipewire::{
    self as pw,
    link::{Link, LinkState},
    loop_::Signal,
    node::{Node, NodeChangeMask, NodeState},
    proxy::{Listener, ProxyT},
    spa::{param::ParamType, utils::dict::DictRef},
    types::ObjectType,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::Duration,
};

// These are candidate music rates, in order of preference, never a forced clock.
const RATES: [u32; 4] = [192000, 176400, 96000, 88200];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Stereo,
    Other,
    InspectFormat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Output {
        target: u64,
        layout: Layout,
        wireless: bool,
    },
    Input {
        target: u64,
        mode: Profile,
    },
    Send {
        target: u64,
    },
    Player,
    Ignore,
}

fn stereo(position: Option<&str>, channels: Option<&str>) -> bool {
    if channels.is_some_and(|c| c != "2") {
        return false;
    }
    match position {
        Some(pos) => {
            let mut names = pos
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|s| !s.is_empty());
            matches!(
                (names.next(), names.next(), names.next()),
                (Some("FL"), Some("FR"), None) | (Some("FR"), Some("FL"), None)
            )
        }
        None => channels == Some("2"),
    }
}

fn call_route(p: &DictRef) -> bool {
    p.get("api.bluez5.profile").is_some_and(|v| {
        ["headset", "handsfree", "hsp", "hfp"]
            .iter()
            .any(|prefix| v.starts_with(prefix))
    })
}

fn classify(p: &DictRef) -> Kind {
    let name = p.get("node.name").unwrap_or_default();
    if let Some(target) = name
        .strip_prefix("hifi-curve.in.")
        .and_then(|s| s.parse().ok())
    {
        if let Some(mode) = Profile::ALL
            .into_iter()
            .find(|v| Some(v.name()) == p.get("hifi-curve.profile"))
        {
            return Kind::Input { target, mode };
        }
        return Kind::Ignore;
    }
    if let Some(target) = name
        .strip_prefix("hifi-curve.out.")
        .and_then(|s| s.parse().ok())
    {
        return Kind::Send { target };
    }
    if p.get("media.class") == Some("Stream/Output/Audio") {
        return Kind::Player;
    }
    if p.get("media.class") != Some("Audio/Sink")
        || p.get("node.link-group").is_some()
        || matches!(p.get("node.virtual"), Some("true" | "1"))
        || (p.get("device.api").is_none() && p.get("device.id").is_none())
    {
        return Kind::Ignore;
    }
    let Some(target) = p.get("object.serial").and_then(|s| s.parse().ok()) else {
        return Kind::Ignore;
    };
    let wireless = p.get("device.api").is_some_and(|v| v.starts_with("bluez"))
        || p.get("api.bluez5.profile").is_some();
    let call = call_route(p);
    let position = p.get("audio.position");
    let channels = p.get("audio.channels");
    let layout = if call {
        Layout::Other
    } else if position.is_none() && channels.is_none() {
        Layout::InspectFormat
    } else if stereo(position, channels) {
        Layout::Stereo
    } else {
        Layout::Other
    };
    Kind::Output {
        target,
        layout,
        wireless,
    }
}

struct Endpoint {
    auto: Option<crate::autoeq::Match>,
    call: bool,
    kind: Kind,
    running: bool,
    formats: Vec<Format>,
    current_rate: Option<u32>,
    driver: Option<u32>,
    process_frames: Option<u32>,
}
impl Endpoint {
    fn eligible(&self) -> bool {
        match self.kind {
            Kind::Output {
                layout: Layout::Stereo,
                ..
            } => true,
            Kind::Output {
                layout: Layout::InspectFormat,
                ..
            } => self.formats.iter().any(Format::is_stereo),
            _ => false,
        }
    }
    fn best(&self) -> Option<u32> {
        RATES
            .into_iter()
            .find(|rate| self.formats.iter().any(|f| f.supports(*rate)))
    }
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<u32, Endpoint>,
    links: BTreeMap<u32, (u32, u32, bool)>,
    workers: BTreeMap<u32, Worker>,
}

impl Graph {
    fn reconcile(&mut self, host: &Host) -> Result<()> {
        let mut desired = BTreeMap::new();
        for (id, output) in &self.nodes {
            if let Kind::Output {
                target, wireless, ..
            } = output.kind
                && output.eligible()
            {
                let hint = if host.high && !wireless {
                    output.best()
                } else {
                    None
                };
                let auto =
                    if matches!(host.profile, Profile::Eq | Profile::EqAir) && host.eq.is_none() {
                        output.auto
                    } else {
                        None
                    };
                desired.insert(*id, (target, hint, auto));
            }
        }
        self.workers
            .retain(|id, w| desired.get(id) == Some(&(w.target, w.hint, w.auto)));
        for (id, (target, hint, auto)) in desired {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.workers.entry(id) {
                entry.insert(host.launch(target, hint, auto)?);
            }
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        let mut outputs = Vec::new();
        for (id, output) in &self.nodes {
            let Kind::Output {
                target, wireless, ..
            } = output.kind
            else {
                continue;
            };
            let eligible = output.eligible();
            let input = self
                .nodes
                .iter()
                .find_map(|(n, endpoint)| match endpoint.kind {
                    Kind::Input { target: t, mode } if t == target => Some((*n, mode)),
                    _ => None,
                });
            let send = self
                .nodes
                .iter()
                .find_map(|(n, endpoint)| (endpoint.kind == Kind::Send { target }).then_some(*n));
            let mut feeding = BTreeSet::new();
            let mut direct = BTreeSet::new();
            let mut channels = 0;
            for &(from, to, active) in self.links.values() {
                if !active {
                    continue;
                }
                if Some(from) == send && to == *id {
                    channels += 1;
                } else if Some(to) == input.map(|p| p.0) {
                    feeding.insert(from);
                } else if to == *id {
                    direct.insert(from);
                }
            }
            let stream_rates: BTreeSet<_> = feeding
                .iter()
                .chain(&direct)
                .filter_map(|n| self.nodes.get(n)?.current_rate)
                .collect();
            // A device can resample between its own PCM format and the graph.
            // Prefer the return stream's negotiated rate for DSP reporting.
            let inlet = input.and_then(|(n, _)| self.nodes.get(&n));
            let outlet = send.and_then(|n| self.nodes.get(&n));
            let stream_rate = outlet
                .and_then(|n| n.current_rate)
                .or_else(|| inlet.and_then(|n| n.current_rate));
            // A rate-less F32P adapter follows the scheduling driver. Keep an
            // unknown driver rate unknown, and distinguish this inference.
            let driver_rate = outlet
                .or(inlet)
                .and_then(|n| self.nodes.get(&n.driver?)?.current_rate);
            let filter_rate = stream_rate.or(driver_rate);
            let frames = inlet
                .and_then(|n| n.process_frames)
                .or_else(|| outlet.and_then(|n| n.process_frames));
            let rate = filter_rate.or(output.current_rate);
            let effective = input
                .zip(rate)
                .map(|((_, mode), rate)| mode.effective(rate));
            let applied = input.and_then(|(id, _)| self.nodes.get(&id)?.auto);
            outputs.push(json!({
                "autoeq":applied.map(|m|m.name),
                "autoeq_weights":applied.map(|m|m.weights),
                "id": id,
                "eligible": eligible,
                "wireless": wireless,
                "call":output.call,
                "running": output.running,
                "rate_hz": output.current_rate,
                "filter_rate_hz": filter_rate,
                "filter_rate_source": stream_rate.map(|_| "format").or_else(|| driver_rate.map(|_| "driver")),
                "reported_delay_frames": frames,
                "algorithmic_delay_frames": effective.filter(|p| p.available()).zip(rate)
                    .map(|(p, r)| p.delay_frames(r)),
                "best_high_rate_hz": if wireless || !eligible { None } else { output.best() },
                "profile": input.map(|(_,mode)| mode.name()),
                "effective_profile":effective.map(Profile::name),
                "stream_rates_hz":stream_rates,
                "streams_into_filter": feeding.len(),
                "direct_streams": direct.len(),
                "active_filter_channels": channels,
            }));
        }
        json!({"outputs":outputs})
    }
}

type Proxies = BTreeMap<u32, (Box<dyn Listener>, Box<dyn ProxyT>)>;

/// A snapshot exits after the registry and node-parameter round trips.
/// A host remains idle on the PipeWire loop until an output or process changes.
pub fn observe(host: Option<Host>) -> Result<Value> {
    pw::init();
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let graph = Rc::new(RefCell::new(Graph::default()));
    let problem = Rc::new(RefCell::new(None::<String>));
    let stop = |signal| {
        let loop_ = main.clone();
        main.loop_().add_signal_local(signal, move || loop_.quit())
    };
    let _term = stop(Signal::TERM);
    let _int = stop(Signal::INT);
    let _child = {
        let loop_ = main.clone();
        let graph = graph.clone();
        let problem = problem.clone();
        main.loop_().add_signal_local(Signal::CHILD, move || {
            if graph.borrow_mut().workers.values_mut().any(Worker::exited) {
                problem.replace(Some(
                    "filter client exited. Returning playback to WirePlumber".into(),
                ));
                loop_.quit();
            }
        })
    };
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_rc(None)?;
    let registry = core.get_registry_rc()?;
    let inspect = host.is_none();
    let pending = Rc::new(Cell::new(core.sync(0)?));
    let _timeout = {
        let loop_ = main.clone();
        let problem = problem.clone();
        main.loop_().add_timer(move |_| {
            problem.replace(Some("PipeWire graph query timed out".into()));
            loop_.quit();
        })
    };
    if inspect {
        let _ = _timeout.update_timer(Some(Duration::from_secs(5)), None);
    }
    let _core_listener = {
        let loop_ = main.clone();
        let fail = main.clone();
        let graph = graph.clone();
        let err = problem.clone();
        let lost = problem.clone();
        let pending = pending.clone();
        core.add_listener_local()
            .done(move |id, seq| {
                if id != pw::core::PW_ID_CORE || seq != pending.get() {
                    return;
                }
                if let Some(host) = &host {
                    if let Err(e) = graph.borrow_mut().reconcile(host) {
                        err.replace(Some(e.to_string()));
                        loop_.quit();
                    }
                } else {
                    loop_.quit();
                }
            })
            .error(move |id, _, _, _| {
                if id == pw::core::PW_ID_CORE {
                    lost.replace(Some("PipeWire connection closed".into()));
                    fail.quit();
                }
            })
            .register()
    };
    let proxies = Rc::new(RefCell::new(Proxies::new()));
    let _registry_listener = {
        let weak = registry.downgrade();
        let core = core.downgrade();
        let query = Rc::new(move || {
            if let Some(core) = core.upgrade()
                && let Ok(seq) = core.sync(0)
            {
                pending.set(seq);
            }
        });
        let add = proxies.clone();
        let remove = proxies.clone();
        let graph_add = graph.clone();
        let graph_remove = graph.clone();
        registry
            .add_listener_local()
            .global(move |obj| {
                let Some(reg) = weak.upgrade() else {
                    return;
                };
                let id = obj.id;
                let graph = graph_add.clone();
                if inspect && obj.type_ == ObjectType::Link {
                    let Ok(link) = reg.bind::<Link, _>(obj) else {
                        return;
                    };
                    let listener = link
                        .add_listener_local()
                        .info(move |info| {
                            graph.borrow_mut().links.insert(
                                id,
                                (
                                    info.output_node_id(),
                                    info.input_node_id(),
                                    matches!(info.state(), LinkState::Active),
                                ),
                            );
                        })
                        .register();
                    add.borrow_mut()
                        .insert(id, (Box::new(listener), Box::new(link)));
                    query();
                    return;
                }
                if obj.type_ != ObjectType::Node {
                    return;
                }
                let media = obj.props.and_then(|p| p.get("media.class"));
                if media != Some("Audio/Sink") && !(inspect && media == Some("Stream/Output/Audio"))
                {
                    return;
                }
                let Ok(node) = reg.bind::<Node, _>(obj) else {
                    return;
                };
                let info_query = query.clone();
                let param_query = query.clone();
                let params = graph.clone();
                let listener = node
                    .add_listener_local()
                    .info(move |info| {
                        let mut state = graph.borrow_mut();
                        let entry = state.nodes.entry(id).or_insert_with(|| Endpoint {
                            auto: None,
                            call: false,
                            kind: Kind::Ignore,
                            running: false,
                            formats: Vec::new(),
                            current_rate: None,
                            driver: None,
                            process_frames: None,
                        });
                        if info.change_mask().contains(NodeChangeMask::STATE) {
                            entry.running = matches!(info.state(), NodeState::Running);
                        }
                        if info.change_mask().contains(NodeChangeMask::PROPS)
                            && let Some(p) = info.props()
                        {
                            entry.driver = p.get("node.driver-id").and_then(|v| v.parse().ok());
                            let kind = classify(p);
                            entry.call = call_route(p);
                            let auto = match kind {
                                Kind::Output { .. } if !inspect => {
                                    p.get("node.description").and_then(crate::autoeq::lookup)
                                }
                                Kind::Input { .. } if inspect => {
                                    p.get("hifi-curve.autoeq").and_then(crate::autoeq::lookup)
                                }
                                _ => None,
                            };
                            if entry.kind != kind || entry.auto != auto {
                                entry.auto = auto;
                                entry.kind = kind;
                                info_query();
                            }
                        }
                    })
                    .param(move |_seq, kind, index, _, pod| {
                        let mut state = params.borrow_mut();
                        let Some(node) = state.nodes.get_mut(&id) else {
                            return;
                        };
                        match kind {
                            ParamType::EnumFormat => {
                                let was_eligible = node.eligible();
                                if index == 0 {
                                    node.formats.clear();
                                }
                                if let Some(f) = pod.and_then(Format::parse) {
                                    node.formats.push(f);
                                }
                                if node.eligible() != was_eligible {
                                    param_query();
                                }
                            }
                            ParamType::Format => {
                                node.current_rate = pod.and_then(Format::negotiated)
                            }
                            ParamType::ProcessLatency => {
                                node.process_frames = pod.and_then(crate::format::process_frames)
                            }
                            _ => {}
                        }
                    })
                    .register();
                if media == Some("Audio/Sink") {
                    node.enum_params(0, Some(ParamType::EnumFormat), 0, u32::MAX);
                }
                if inspect {
                    node.enum_params(0, Some(ParamType::Format), 0, 1);
                    if obj
                        .props
                        .and_then(|p| p.get("node.name"))
                        .is_some_and(|name| name.starts_with("hifi-curve."))
                    {
                        node.enum_params(0, Some(ParamType::ProcessLatency), 0, 1);
                    }
                }
                add.borrow_mut()
                    .insert(id, (Box::new(listener), Box::new(node)));
                query();
            })
            .global_remove(move |id| {
                remove.borrow_mut().remove(&id);
                let mut state = graph_remove.borrow_mut();
                state.nodes.remove(&id);
                state.links.remove(&id);
                state.workers.remove(&id);
            })
            .register()
    };
    main.run();
    graph.borrow_mut().workers.clear();
    if let Some(e) = problem.take() {
        return Err(e.into());
    }
    let report = graph.borrow().snapshot();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incompatible_layouts_are_skipped() {
        assert!(stereo(Some("[ FL, FR ]"), Some("2")));
        assert!(stereo(Some("[ FR FL ]"), None));
        assert!(stereo(None, Some("2")));
        assert!(!stereo(Some("[ MONO ]"), Some("1")));
        assert!(!stereo(Some("[ FL FR FC LFE ]"), None));
        assert!(!stereo(Some("[ AUX0 AUX1 ]"), Some("2")));
        assert!(!stereo(None, None));
    }

    #[test]
    fn air_follows_the_filter_clock_and_direct_streams_remain_visible() {
        let mut graph = Graph::default();
        let output = Kind::Output {
            target: 200,
            layout: Layout::Stereo,
            wireless: false,
        };
        let input = Kind::Input {
            target: 200,
            mode: Profile::Air,
        };
        for (id, kind, rate) in [
            (1, output, 48000),
            (2, input, 96000),
            (3, Kind::Send { target: 200 }, 96000),
            (4, Kind::Player, 44100),
            (5, Kind::Player, 48000),
        ] {
            graph.nodes.insert(
                id,
                Endpoint {
                    auto: None,
                    call: false,
                    kind,
                    running: true,
                    formats: vec![],
                    current_rate: Some(rate),
                    driver: None,
                    process_frames: None,
                },
            );
        }
        graph.links.extend([
            (10, (3, 1, true)),
            (11, (3, 1, true)),
            (12, (4, 2, true)),
            (13, (4, 2, true)),
            (14, (5, 1, true)),
            (15, (5, 2, false)),
        ]);
        let status = graph.snapshot();
        let out = &status["outputs"][0];
        assert_eq!(out["filter_rate_hz"], 96000);
        assert_eq!(out["rate_hz"], 48000);
        assert_eq!(out["effective_profile"], "balanced");
        assert_eq!(out["algorithmic_delay_frames"], 80);
        assert_eq!(out["streams_into_filter"], 1);
        assert_eq!(out["direct_streams"], 1);
        assert_eq!(out["active_filter_channels"], 2);
        assert_eq!(out["stream_rates_hz"], json!([44100, 48000]));
        for n in [2, 3] {
            let ep = graph.nodes.get_mut(&n).unwrap();
            ep.current_rate = None;
            ep.driver = Some(1);
            ep.process_frames = Some(296);
        }
        let status = graph.snapshot();
        let out = &status["outputs"][0];
        assert_eq!(out["filter_rate_hz"], 48000);
        assert_eq!(out["filter_rate_source"], "driver");
        assert_eq!(out["reported_delay_frames"], 296);
        assert_eq!(out["effective_profile"], "air");
    }

    #[test]
    fn wireless_outputs_without_layout_props_use_enum_format() {
        let mut graph = Graph::default();
        graph.nodes.insert(
            64,
            Endpoint {
                auto: None,
                call: false,
                kind: Kind::Output {
                    target: 789,
                    layout: Layout::InspectFormat,
                    wireless: true,
                },
                running: false,
                formats: vec![],
                current_rate: None,
                driver: None,
                process_frames: None,
            },
        );
        assert_eq!(graph.snapshot()["outputs"][0]["eligible"], false);

        graph
            .nodes
            .get_mut(&64)
            .unwrap()
            .formats
            .push(Format::stereo_for_test());
        let out = &graph.snapshot()["outputs"][0];
        assert_eq!(out["eligible"], true);
        assert_eq!(out["wireless"], true);
        assert_eq!(out["best_high_rate_hz"], Value::Null);
    }
}
