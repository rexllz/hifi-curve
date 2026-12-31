//! Event-driven playback discovery. No application names, media titles, hardware
//! identifiers, microphone streams or samples are retained by the controller.
use crate::{
    Result,
    format::{Format, Pcm},
    host::{Host, Worker},
};
use hifi_curve::{
    Profile,
    live::{Guard, Route},
    meter,
};
use pipewire::{
    self as pw,
    link::{Link, LinkState},
    loop_::Signal,
    metadata::Metadata,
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
    time::{Duration, Instant},
};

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
        multirate: bool,
    },
    Send {
        target: u64,
    },
    Player,
    Relay,
    Speech,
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

fn bluetooth(p: &DictRef) -> bool {
    p.get("device.api").is_some_and(|v| v.starts_with("bluez"))
        || p.get("device.bus")
            .is_some_and(|v| v.eq_ignore_ascii_case("bluetooth"))
        || ["api.bluez5.profile", "api.bluez5.codec"]
            .iter()
            .any(|k| p.get(k).is_some_and(|v| !v.trim().is_empty()))
}
fn call_route(p: &DictRef) -> bool {
    bluetooth(p)
        && p.get("api.bluez5.profile")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| p.get("device.profile.name"))
            .is_some_and(|v| {
                let mut parts = v.trim().split(['-', '_']);
                let role = parts.next().unwrap_or_default();
                (role.eq_ignore_ascii_case("bap")
                    && parts
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case("duplex")))
                    || ["headset", "handsfree", "hsp", "hfp"]
                        .iter()
                        .any(|name| role.eq_ignore_ascii_case(name))
            })
}

// PipeWire media.role values and the corresponding PulseAudio names.
// Untagged media can still be verified by its PCM format and active links.
fn player_kind(role: Option<&str>) -> Kind {
    let Some(role) = role else {
        return Kind::Player;
    };
    if [
        "Communication",
        "Phone",
        "Notification",
        "Event",
        "Accessibility",
        "A11y",
    ]
    .iter()
    .any(|r| role.eq_ignore_ascii_case(r))
    {
        Kind::Speech
    } else if ["DSP", "Production", "Test"]
        .iter()
        .any(|r| role.eq_ignore_ascii_case(r))
    {
        Kind::Ignore
    } else {
        Kind::Player
    }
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
            return Kind::Input {
                target,
                mode,
                multirate: p.get("hifi-curve.air-bridge") == Some("true"),
            };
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
        // These are playback roles, never microphone/capture nodes.
        let role = player_kind(p.get("media.role"));
        // A filter or loopback can hide several players behind a single
        // stereo connection. Do not follow its internal links upstream.
        let relay = p
            .get("node.link-group")
            .is_some_and(|s| !s.trim().is_empty())
            || matches!(p.get("node.virtual"), Some("true" | "1"));
        return if role == Kind::Player && relay {
            Kind::Relay
        } else {
            role
        };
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
    let wireless = bluetooth(p);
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
    manual: Option<String>,
    high: Option<bool>,
    instance: Option<String>,
    meter: Option<String>,
    auto: Option<crate::autoeq::Match>,
    codec: Option<String>,
    call: bool,
    game: bool,
    kind: Kind,
    running: bool,
    formats: Vec<Format>,
    current_rate: Option<u32>,
    pcm: Pcm,
    incompatible: bool,
    negotiated_stereo: bool,
    driver: Option<u32>,
    process_frames: Option<u32>,
}
impl Endpoint {
    // Announced channel layout and supported formats are enough to
    // attach an EQ. Wait for the actual signal before generating audio.
    fn confirmed_pcm(&self) -> bool {
        self.negotiated_stereo
            && self.pcm.channels == Some(2)
            && self.pcm.sample.is_some()
            && !self.incompatible
    }
    fn owned_by(&self, worker: &Worker) -> bool {
        matches!(self.kind, Kind::Input { target, .. } if target == worker.target)
            && self.instance.as_deref() == Some(worker.instance.as_str())
    }
    fn eligible(&self) -> bool {
        if self.incompatible {
            return false;
        }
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
        hifi_curve::HIGH_RATES
            .into_iter()
            .find(|rate| self.formats.iter().any(|f| f.supports(*rate)))
    }
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<u32, Endpoint>,
    // A playback monitor can receive a copy without changing the return
    // route. Keep just the registry IDs, never bind or inspect capture.
    monitors: BTreeSet<u32>,
    links: BTreeMap<u32, (u32, u32, bool)>,
    ports: BTreeMap<u32, (u32, u32)>,
    // A reused port ID can precede its parent in the registry. Drop tags
    // outside playback at the sync barrier, before using the graph.
    playback_nodes: BTreeSet<u32>,
    sides: BTreeMap<u32, (u32, Side)>,
    workers: BTreeMap<u32, Worker>,
    failed: BTreeSet<u32>,
    armed: BTreeSet<u32>,
    suspect: BTreeMap<u32, Instant>,
    draining: Vec<(Instant, Worker)>,
}

// Link events arrive separately. Allow a short negotiation window, then
// give policy a chance to relink playback before disconnecting the client.
const DISABLED: &str = "filter.smart.disabled";
const SETTLE: Duration = Duration::from_millis(400);
// A node removal can leave a WirePlumber session item without properties
// until its removal hook runs. A filters metadata write immediately rescans
// those items. Give policy a separate turn before requesting that rescan.
const POLICY_GRACE: Duration = Duration::from_millis(25);
const RELINK: Duration = Duration::from_millis(120);

// Port order and local port numbers are not channel positions. Registry
// channel tags let us distinguish a crossed pair from two valid stereo links.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Side {
    Left,
    Right,
}

#[derive(Default)]
struct StereoPair {
    count: usize,
    previous: Option<(u32, u32)>,
    sides: [bool; 2],
    invalid: bool,
}

impl StereoPair {
    fn add(&mut self, graph: &Graph, link: u32, from: u32, to: u32, mono: bool) {
        self.count += 1;
        let Some(&(a, b)) = graph.ports.get(&link) else {
            return;
        };
        if let Some((x, y)) = self.previous.replace((a, b)) {
            // One mono port may feed both sides. Each destination still needs its own link.
            self.invalid |= (!mono && x == a) || y == b;
        }
        let position = |port, node| {
            graph
                .sides
                .get(&port)
                .and_then(|&(parent, side)| (parent == node).then_some(side))
        };
        if let Some(sink) = position(b, to) {
            // A mono source may carry either channel tag. Verify its two
            // destinations independently and leave synthesis to stereo PCM.
            if !mono {
                let Some(source) = position(a, from) else {
                    return;
                };
                self.invalid |= source != sink;
            }
            self.invalid |= self.sides[sink as usize];
            self.sides[sink as usize] = true;
        }
    }

    fn verified(&self) -> bool {
        self.count == 2 && !self.invalid && self.sides == [true, true]
    }
}

/// One view of the graph for both route policy and the public snapshot.
/// Keep both legs of each filter distinct from direct playback.
#[derive(Default)]
struct Path {
    input: Option<(u32, Profile, bool)>,
    send: Option<u32>,
    feeding: BTreeSet<u32>,
    direct: BTreeSet<u32>,
    incoming: usize,
    channels: usize,
    wrong_return: bool,
    broken_input: bool,
    incomplete_ports: bool,
    conflict: bool,
    feedback: bool,
}
impl Path {
    fn linked(&self) -> bool {
        !self.feeding.is_empty() && !self.broken_path()
    }
    // A second copy of the same player is different from two players
    // sharing an output. A delayed dry copy can also cause an echo.
    fn fault(&self) -> Option<&'static str> {
        if self.feedback {
            Some("feedback")
        } else if !self.feeding.is_disjoint(&self.direct) {
            Some("duplicate")
        } else if !self.feeding.is_empty()
            && (self.channels != 2 || self.wrong_return || self.broken_input || self.conflict)
        {
            Some("stereo")
        } else {
            None
        }
    }
    fn broken_path(&self) -> bool {
        self.fault().is_some()
    }
    fn source(&self) -> Option<u32> {
        (self.feeding.len() == 1).then(|| *self.feeding.first().unwrap())
    }
}

impl Graph {
    fn port(&mut self, id: u32, node: u32, channel: Option<&str>) -> bool {
        let side = match channel {
            Some("FL") => Side::Left,
            Some("FR") => Side::Right,
            _ => return false,
        };
        self.sides.insert(id, (node, side));
        true
    }

    fn finish_registry(&mut self) {
        self.sides
            .retain(|_, (node, _)| self.playback_nodes.contains(node));
    }

    fn remove_ports(&mut self, id: u32) -> bool {
        let port = self.sides.remove(&id).is_some();
        if self.playback_nodes.remove(&id) {
            self.sides.retain(|_, (node, _)| *node != id);
        }
        port
    }

    fn path(&self, id: u32, target: u64) -> Path {
        let mut path = Path::default();
        for (&n, endpoint) in &self.nodes {
            match endpoint.kind {
                Kind::Input {
                    target: t,
                    mode,
                    multirate,
                } if t == target => {
                    path.conflict |= path.input.replace((n, mode, multirate)).is_some();
                }
                Kind::Send { target: t } if t == target => {
                    path.conflict |= path.send.replace(n).is_some();
                }
                _ => {}
            }
        }
        let mut returned = StereoPair::default();
        let mut stereo = BTreeMap::<u32, StereoPair>::new();
        for (&link, &(from, to, active)) in &self.links {
            if !active {
                continue;
            }
            // Reject direct cycles through the return, the inlet's own
            // monitor or the destination monitor. Ordinary capture taps
            // only receive samples and cannot satisfy this condition.
            path.feedback |= Some(to) == path.input.map(|p| p.0)
                && (from == id || from == to || Some(from) == path.send);
            if Some(from) == path.send {
                if to == id {
                    returned.add(self, link, from, to, false);
                } else if !self.monitors.contains(&to) {
                    path.conflict = true;
                }
            } else if Some(to) == path.input.map(|p| p.0) {
                path.feeding.insert(from);
                path.incoming += 1;
                if let Some(player) = self.nodes.get(&from) {
                    let mono = player.pcm.channels == Some(1);
                    if mono || player.negotiated_stereo {
                        stereo
                            .entry(from)
                            .or_default()
                            .add(self, link, from, to, mono);
                    }
                }
            } else if to == id {
                path.direct.insert(from);
            }
        }
        // Check both input legs for a mono or stereo PCM player. A
        // multichannel downmix may legitimately expose more connections.
        path.channels = returned.count;
        path.wrong_return = returned.invalid;
        path.broken_input = stereo.values().any(|pair| pair.count != 2 || pair.invalid);
        // A missing label can keep EQ playing. Only a positive conflict
        // or a physically broken pair can trigger filter withdrawal.
        path.incomplete_ports =
            !returned.verified() || stereo.values().any(|pair| !pair.verified());
        path
    }
    fn route(&self, id: u32, path: &Path, wireless: bool) -> Route {
        let output = &self.nodes[&id];
        let player = path.source().and_then(|n| self.nodes.get(&n));
        let running = |n: u32| self.nodes.get(&n).is_some_and(|node| node.running);
        let guard = if player.is_some_and(|p| p.kind == Kind::Speech) {
            Guard::Speech
        } else if !path.direct.is_empty() && !path.feeding.is_empty() {
            Guard::Concurrent
        } else if player.is_some_and(|p| p.kind == Kind::Relay) {
            Guard::Indirect
        } else if !path.linked()
            || path.incomplete_ports
            || path.incoming != 2
            || !output.running
            || !output.eligible()
            || !output.confirmed_pcm()
            || !path.send.is_some_and(running)
            || !path.input.is_some_and(|(n, ..)| running(n))
            || !player.is_some_and(|n| n.running && n.confirmed_pcm() && n.kind == Kind::Player)
        {
            Guard::Incomplete
        } else {
            Guard::Open
        };
        Route {
            device_hz: output.current_rate,
            source_hz: player.and_then(|n| n.current_rate),
            streams: u8::try_from(path.feeding.len()).unwrap_or(u8::MAX),
            wireless,
            guard,
        }
    }
    /// A new filter starts disabled. Set an override only on this host's
    /// own endpoint, then delete it while the node still exists. Removing
    /// an active sink under an HTML media stream can pause the player.
    fn configure(&mut self, metadata: &Metadata, enable: bool) -> bool {
        let mut changed = false;
        for (&id, node) in &self.nodes {
            if self.workers.values().any(|w| node.owned_by(w))
                || (!enable && self.draining.iter().any(|(_, w)| node.owned_by(w)))
            {
                if enable && self.armed.insert(id) {
                    metadata.set_property(id, DISABLED, Some("Spa:String:JSON"), Some("false"));
                } else if !enable && self.armed.remove(&id) {
                    metadata.set_property(id, DISABLED, None, None);
                    changed = true;
                }
            }
        }
        changed
    }

    fn retire(&mut self, id: u32) {
        self.suspect.remove(&id);
        let Some(mut worker) = self.workers.remove(&id) else {
            return;
        };
        worker.set_route(Route::default(), None);
        if self
            .nodes
            .iter()
            .any(|(id, n)| self.armed.contains(id) && n.owned_by(&worker))
        {
            self.draining.push((Instant::now() + POLICY_GRACE, worker));
        }
    }

    fn drain_due(&mut self, now: Instant, policy: Option<&Metadata>) {
        self.draining.retain_mut(|(due, worker)| {
            if now < *due {
                return true;
            }
            // First deadline clears only this instance's override. Check
            // ownership again since PipeWire can reuse a removed node id.
            // On the second deadline the override is gone, so drop the worker.
            if let Some(m) = policy
                && let Some((&id, _)) = self.nodes.iter().find(|(_, n)| n.owned_by(worker))
                && self.armed.remove(&id)
            {
                m.set_property(id, DISABLED, None, None);
                *due = now + RELINK;
                return true;
            }
            false
        });
    }

    fn failed_return(&mut self, id: u32, broken: bool, now: Instant) -> bool {
        if !broken {
            self.suspect.remove(&id);
            return false;
        }
        now >= *self.suspect.entry(id).or_insert(now + SETTLE)
    }

    fn reap(&mut self) {
        // Quarantine only this output until it is reconnected. Repeated
        // respawns would interrupt unrelated players on every failure.
        self.workers.retain(|id, worker| {
            let failed = worker.exited();
            if failed {
                self.failed.insert(*id);
                eprintln!("A playback worker exited. Leaving its output to WirePlumber.");
            }
            !failed
        });
    }

    fn reconcile(&mut self, host: &Host, policy: Option<&Metadata>) -> Option<Duration> {
        let now = Instant::now();
        self.drain_due(now, policy);
        self.suspect.retain(|id, _| self.workers.contains_key(id));
        let mut desired = BTreeMap::new();
        for (id, output) in &self.nodes {
            if let Kind::Output {
                target, wireless, ..
            } = output.kind
                && output.eligible()
                && policy.is_some()
                && !self.failed.contains(id)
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
        let stale: Vec<_> = self
            .workers
            .iter()
            .filter_map(|(&id, w)| {
                (desired.get(&id) != Some(&(w.target, w.hint, w.auto))).then_some(id)
            })
            .collect();
        for id in stale {
            self.retire(id);
        }
        for (id, (target, hint, auto)) in desired {
            if self.draining.iter().any(|(_, w)| w.target == target) {
                continue;
            }
            let path = self.path(id, target);
            if self.workers.contains_key(&id)
                && (path.feedback || self.failed_return(id, path.broken_path(), now))
            {
                eprintln!("Invalid playback path. Returning this output to WirePlumber.");
                self.failed.insert(id);
                self.retire(id);
                continue;
            }
            let (route, source) = if host.profile.uses_air() || host.profile == Profile::Eq {
                let wireless = matches!(self.nodes[&id].kind, Kind::Output { wireless: true, .. });
                (self.route(id, &path, wireless), path.source())
            } else {
                (Route::default(), None)
            };
            match self.workers.entry(id) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    match host.launch(target, hint, auto, route) {
                        Ok(worker) => {
                            entry.insert(worker);
                        }
                        Err(e) => {
                            self.failed.insert(id);
                            eprintln!("Leaving an output to WirePlumber after a filter error: {e}");
                        }
                    }
                }
                std::collections::btree_map::Entry::Occupied(entry) => {
                    entry.into_mut().set_route(route, source);
                }
            }
        }
        if let Some(m) = policy {
            self.configure(m, true);
        }
        self.suspect
            .values()
            .chain(self.draining.iter().map(|(t, _)| t))
            .min()
            .map(|t| {
                t.saturating_duration_since(Instant::now())
                    .max(Duration::from_nanos(1))
            })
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
            let path = self.path(*id, target);
            let route = self.route(*id, &path, wireless);
            let linked = eligible && output.running && path.linked();
            let fault = path.fault();
            let filtered_game = linked
                && path
                    .feeding
                    .iter()
                    .any(|n| self.nodes.get(n).is_some_and(|p| p.game && p.running));
            let Path {
                input,
                send,
                feeding,
                direct,
                channels,
                ..
            } = path;
            let stream_rates: BTreeSet<_> = feeding
                .iter()
                .chain(&direct)
                .filter_map(|n| self.nodes.get(n)?.current_rate)
                .collect();
            // Keep each clock paired with its sample type and channel count.
            // Multiple different players may share a rate. Never expose
            // their names or use an advertised device capability as PCM.
            let stream_pcm: Vec<_> = feeding.iter().map(|n|(n,true))
                .chain(direct.iter().map(|n|(n,false)))
                .map(|(n,filtered)| {
                    let player = self.nodes.get(n);
                    let pcm = player.map(|n| n.pcm).unwrap_or_default();
                    json!({"rate_hz":player.and_then(|n| n.current_rate),
                           "sample_format":pcm.sample, "channels":pcm.channels, "filtered":filtered})
                }).collect();
            // A device can resample between its own PCM format and the graph.
            // Prefer the return stream's negotiated rate for DSP reporting.
            let inlet = input.and_then(|(n, ..)| self.nodes.get(&n));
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
            let name = inlet.and_then(|n| n.meter.as_deref());
            let film = name.is_some_and(meter::is_film);
            let classic_meter = name.is_some_and(meter::is_classic);
            let air_meter = name.filter(|n| meter::is_air(n));
            let plan = input
                .zip(rate)
                .map(|((_, mode, multi), rate)| mode.plan_for(rate, multi, film));
            // One immutable snapshot for all five bands. A manual choice
            // masks this output's AutoEq match until automatic mode returns.
            let session = name.and_then(meter::session);
            let selected = session.and_then(|id| id.read(&meter::runtime().ok()?).ok());
            let manual = if session.is_some() {
                selected.and_then(|curve| curve.text())
            } else {
                inlet.and_then(|n| n.manual.clone())
            };
            let eq_known = session.is_none() || selected.is_some();
            let applied = inlet
                .filter(|_| eq_known && manual.is_none())
                .and_then(|n| n.auto);
            let reading = name
                .filter(|_| linked)
                .and_then(|name| meter::Meter::reading(&meter::runtime().ok()?, name).ok())
                .filter(|r| r.route == route);
            let peak = reading.and_then(|r| r.peak_guard_recent);
            let report = reading.filter(|_| air_meter.is_some()).and_then(|r| r.air);
            let live = report.map(|r| {
                let addition = reading
                    .filter(|v| v.route.hold().is_none())
                    .and_then(|v| v.addition_tenths_db)
                    .map(|n| f64::from(n) / 10.);
                json!({
                    "state":r.state.name(),"edge_hz":r.edge_hz,
                    "addition_db":addition,
                    "ceiling_hz":r.ceiling_hz,"activity_percent":r.activity_percent,
                    "mixed":route.streams>1 || route.guard == Guard::Concurrent,"tracked_streams":route.streams,
                    "source_hz":route.source_hz,"device_hz":route.device_hz,
                    "wireless":route.wireless
                })
            });
            outputs.push(json!({
                "adaptive":air_meter.is_some() && !classic_meter,
                "peak_guard_recent":peak,
                "classic_meter":classic_meter,
                "film":film,
                "filter_linked":linked,
                "link_fault":fault,
                "air_hold":air_meter.and_then(|_| route.hold().map(|s| s.name())),
                "air_status":live,
                "autoeq":applied.map(|m|m.name),
                "autoeq_weights":applied.map(|m|m.weights),
                "manual_eq":manual,
                "eq_readable":eq_known,
                "live_eq":session.is_some(),
                "high_preference":inlet.and_then(|n|n.high),
                "id": id,
                "object_serial": target,
                "eligible": eligible,
                "wireless": wireless,
                "bluetooth_codec":output.codec,
                "call":output.call,
                "running": output.running,
                "rate_hz": output.current_rate,
                "filter_rate_hz": filter_rate,
                "filter_rate_source": stream_rate.map(|_| "format").or_else(|| driver_rate.map(|_| "driver")),
                "reported_delay_frames": frames,
                "algorithmic_delay_frames": plan.filter(|(p, _)| p.available()).map(|(_, frames)| frames),
                "best_high_rate_hz": if wireless || !eligible { None } else { output.best() },
                "profile": input.map(|(_,mode,_)| mode.name()),
                "effective_profile":plan.map(|(p, _)| p.name()),
                "air_model_rate_hz":plan.filter(|(p, _)| p.uses_air() && p.available()).map(|_| 48000),
                "stream_rates_hz":stream_rates,
                "stream_pcm":stream_pcm,
                "filtered_game":filtered_game,
                "sample_format":output.pcm.sample,
                "channels":output.pcm.channels,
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
    let stopping = Rc::new(Cell::new(false));
    let stop = |signal| {
        let loop_ = main.clone();
        let stopping = stopping.clone();
        main.loop_().add_signal_local(signal, move || {
            stopping.set(true);
            loop_.quit();
        })
    };
    let _term = stop(Signal::TERM);
    let _int = stop(Signal::INT);
    let _child = {
        let graph = graph.clone();
        main.loop_()
            .add_signal_local(Signal::CHILD, move || graph.borrow_mut().reap())
    };
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_rc(None)?;
    let registry = core.get_registry_rc()?;
    let inspect = host.is_none();
    let follow = host.is_some();
    let pending = Rc::new(Cell::new(core.sync(0)?));
    let wake = Rc::new(Cell::new(None));
    let policy = Rc::new(RefCell::new(None::<(u32, Metadata)>));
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
    let recheck = {
        let weak = core.downgrade();
        let pending = pending.clone();
        main.loop_().add_timer(move |_| {
            if let Some(core) = weak.upgrade()
                && let Ok(seq) = core.sync(0)
            {
                pending.set(seq);
            }
        })
    };
    let _core_listener = {
        let loop_ = main.clone();
        let fail = main.clone();
        let graph = graph.clone();
        let lost = problem.clone();
        let pending = pending.clone();
        let stopping = stopping.clone();
        let enable = policy.clone();
        let wake = wake.clone();
        core.add_listener_local()
            .done(move |id, seq| {
                if stopping.get() || id != pw::core::PW_ID_CORE || seq != pending.get() {
                    return;
                }
                graph.borrow_mut().finish_registry();
                if let Some(host) = &host {
                    let policy = enable.borrow();
                    if let Some(wait) = graph
                        .borrow_mut()
                        .reconcile(host, policy.as_ref().map(|(_, m)| m))
                    {
                        wake.set(Some(wait));
                        loop_.quit();
                    }
                } else {
                    loop_.quit();
                }
            })
            .error(move |id, _, res, _| {
                // During a hotplug a proxy can disappear between enumeration
                // and a request for its params. The core itself is still alive.
                if id == pw::core::PW_ID_CORE && res != -libc::ENOENT {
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
        let removal_query = query.clone();
        let remove = proxies.clone();
        let graph_add = graph.clone();
        let metadata = policy.clone();
        let remove_policy = policy.clone();
        let graph_remove = graph.clone();
        registry
            .add_listener_local()
            .global(move |obj| {
                let Some(reg) = weak.upgrade() else {
                    return;
                };
                let id = obj.id;
                let graph = graph_add.clone();
                if !inspect
                    && obj.type_ == ObjectType::Metadata
                    && obj.props.and_then(|p| p.get("metadata.name")) == Some("filters")
                    && let Ok(proxy) = reg.bind::<Metadata, _>(obj)
                {
                    metadata.replace(Some((id, proxy)));
                    graph.borrow_mut().armed.clear();
                    query();
                    return;
                }
                if obj.type_ == ObjectType::Port {
                    if let Some(p) = obj.props
                        && let Some(node) = p.get("node.id").and_then(|s| s.parse().ok())
                        && graph.borrow_mut().port(id, node, p.get("audio.channel"))
                        && follow
                    {
                        query();
                    }
                    return;
                }
                if obj.type_ == ObjectType::Link {
                    let Ok(link) = reg.bind::<Link, _>(obj) else {
                        return;
                    };
                    let link_query = query.clone();
                    let listener = link
                        .add_listener_local()
                        .info(move |info| {
                            let endpoints = (
                                info.output_node_id(),
                                info.input_node_id(),
                                matches!(info.state(), LinkState::Active),
                            );
                            let ports = (info.output_port_id(), info.input_port_id());
                            let mut state = graph.borrow_mut();
                            let old = state.links.insert(id, endpoints);
                            let prior_ports = state.ports.insert(id, ports);
                            if follow && (old != Some(endpoints) || prior_ports != Some(ports)) {
                                link_query();
                            }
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
                if media == Some("Stream/Input/Audio") {
                    graph.borrow_mut().monitors.insert(id);
                    query();
                    return;
                }
                if media != Some("Audio/Sink") && media != Some("Stream/Output/Audio") {
                    return;
                }
                let Ok(node) = reg.bind::<Node, _>(obj) else {
                    return;
                };
                graph.borrow_mut().playback_nodes.insert(id);
                let info_query = query.clone();
                let param_query = query.clone();
                let params = graph.clone();
                let listener = node
                    .add_listener_local()
                    .info(move |info| {
                        let mut state = graph.borrow_mut();
                        let entry = state.nodes.entry(id).or_insert_with(|| Endpoint {
                            manual: None,
                            high: None,
                            instance: None,
                            meter: None,
                            auto: None,
                            codec: None,
                            call: false,
                            game: false,
                            kind: Kind::Ignore,
                            running: false,
                            formats: Vec::new(),
                            current_rate: None,
                            pcm: Pcm::default(),
                            incompatible: false,
                            negotiated_stereo: false,
                            driver: None,
                            process_frames: None,
                        });
                        if info.change_mask().contains(NodeChangeMask::STATE) {
                            let running = matches!(info.state(), NodeState::Running);
                            if follow && entry.running != running {
                                info_query();
                            }
                            entry.running = running;
                        }
                        if info.change_mask().contains(NodeChangeMask::PROPS)
                            && let Some(p) = info.props()
                        {
                            entry.driver = p.get("node.driver-id").and_then(|v| v.parse().ok());
                            let kind = classify(p);
                            if !inspect && matches!(kind, Kind::Input { .. }) {
                                entry.instance = p.get("hifi-curve.instance").map(str::to_owned);
                            }
                            entry.meter = if inspect && matches!(kind, Kind::Input { .. }) {
                                p.get("hifi-curve.meter").map(str::to_owned)
                            } else {
                                None
                            };
                            entry.call = call_route(p);
                            if inspect && matches!(kind, Kind::Output { .. }) {
                                entry.codec =
                                    p.get("api.bluez5.codec").and_then(crate::bluetooth::codec);
                            }
                            // A hint for the controls only. Do not infer app identity
                            // or change a live clock when a game starts.
                            entry.game = inspect
                                && p.get("media.class") == Some("Stream/Output/Audio")
                                && p.get("media.role")
                                    .is_some_and(|s| s.eq_ignore_ascii_case("Game"));
                            let auto = match kind {
                                Kind::Output { .. } if !inspect => {
                                    p.get("node.description").and_then(crate::autoeq::lookup)
                                }
                                Kind::Input { .. } if inspect => {
                                    entry.high =
                                        p.get("hifi-curve.high-rate").and_then(|v| v.parse().ok());
                                    entry.manual = p
                                        .get("hifi-curve.manual-eq")
                                        .and_then(|s| hifi_curve::eq::parse(s).ok())
                                        .map(|g| g.map(|db| db.to_string()).join(","));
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
                                let best = node.best();
                                if index == 0 {
                                    node.formats.clear();
                                }
                                if let Some(f) = pod.and_then(Format::parse) {
                                    node.formats.push(f);
                                }
                                if node.eligible() != was_eligible || best != node.best() {
                                    param_query();
                                }
                            }
                            ParamType::Format => {
                                let format = pod.and_then(Format::negotiated);
                                let rate = format.as_ref().and_then(Format::current);
                                let pcm = format.as_ref().map(Format::pcm).unwrap_or_default();
                                let negotiated_stereo =
                                    format.as_ref().is_some_and(Format::is_stereo);
                                let incompatible = pod.is_some()
                                    && format.as_ref().is_none_or(Format::incompatible);
                                if (follow
                                    && (node.current_rate != rate
                                        || node.pcm != pcm
                                        || node.negotiated_stereo != negotiated_stereo))
                                    || node.incompatible != incompatible
                                {
                                    param_query();
                                }
                                node.current_rate = rate;
                                node.pcm = pcm;
                                node.negotiated_stereo = negotiated_stereo;
                                node.incompatible = incompatible;
                            }
                            ParamType::ProcessLatency => {
                                node.process_frames = pod.and_then(crate::format::process_frames)
                            }
                            _ => {}
                        }
                    })
                    .register();
                if !inspect && media == Some("Audio/Sink") {
                    node.subscribe_params(&[ParamType::Format, ParamType::EnumFormat]);
                } else if follow {
                    node.subscribe_params(&[ParamType::Format]);
                } else if media == Some("Audio/Sink") {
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
                if remove_policy
                    .borrow()
                    .as_ref()
                    .is_some_and(|(n, _)| *n == id)
                {
                    remove_policy.take();
                    removal_query();
                }
                remove.borrow_mut().remove(&id);
                let mut state = graph_remove.borrow_mut();
                let removed_node = state.nodes.remove(&id).is_some();
                let removed_monitor = state.monitors.remove(&id);
                let removed_side = state.remove_ports(id);
                if removed_node {
                    for worker in state.workers.values_mut() {
                        worker.forget_source(id);
                    }
                }
                state.ports.remove(&id);
                let removed_link = state.links.remove(&id).is_some();
                state.retire(id);
                state.failed.remove(&id);
                state.armed.remove(&id);
                if follow && (removed_node || removed_link || removed_monitor || removed_side) {
                    removal_query();
                }
            })
            .register()
    };
    loop {
        main.run();
        if stopping.get() || problem.borrow().is_some() {
            break;
        }
        let Some(wait) = wake.take() else { break };
        // Only a pending retry wakes this otherwise event-driven loop.
        let _ = recheck.update_timer(Some(wait), None);
    }
    stopping.set(true);
    // Continue dispatching removals while policy settles. Neither timer
    // blocks the worker audio callbacks or runs on an inspection request.
    let dispatch = |duration| {
        let loop_ = main.clone();
        let timer = main.loop_().add_timer(move |_| loop_.quit());
        if timer
            .update_timer(Some(duration), None)
            .into_result()
            .is_ok()
        {
            main.run();
        }
    };
    if problem.borrow().is_none() && !graph.borrow().armed.is_empty() {
        dispatch(POLICY_GRACE);
    }
    let drain = problem.borrow().is_none()
        && policy
            .borrow()
            .as_ref()
            .is_some_and(|(_, m)| graph.borrow_mut().configure(m, false));
    if drain {
        // Bound shutdown even on a nonresponsive policy manager. Keep the
        // connection alive for linking policy and client notifications.
        dispatch(RELINK);
    }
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
    fn only_a_persistent_fault_with_an_active_input_triggers_withdrawal() {
        let mut path = Path::default();
        assert!(!path.broken_path());
        path.feeding.insert(279);
        assert!(path.broken_path());
        path.channels = 1;
        assert!(path.broken_path());
        path.channels = 2;
        assert!(!path.broken_path());
        path.wrong_return = true;
        assert!(path.broken_path());

        let mut graph = Graph::default();
        let now = Instant::now();
        assert!(!graph.failed_return(23, true, now));
        assert!(!graph.failed_return(24, true, now));
        assert!(!graph.failed_return(23, true, now + SETTLE / 2));
        assert!(!graph.failed_return(24, false, now + SETTLE / 2));
        assert!(graph.failed_return(23, true, now + SETTLE));
        assert!(!graph.failed_return(24, true, now + SETTLE));
    }

    #[test]
    fn compatible_media_roles_use_the_same_hold_across_protocols() {
        for role in [
            "communication",
            "Phone",
            "EVENT",
            "Notification",
            "a11y",
            "Accessibility",
        ] {
            assert_eq!(player_kind(Some(role)), Kind::Speech);
        }
        for role in ["test", "DSP", "Production"] {
            assert_eq!(player_kind(Some(role)), Kind::Ignore);
        }
        for role in [
            Some("Game"),
            Some("video"),
            Some("Music"),
            Some("ArchiveListening"),
            None,
        ] {
            assert_eq!(player_kind(role), Kind::Player);
        }
    }

    #[test]
    fn sync_resolves_early_ports_and_forgets_unrelated_or_reused_ids() {
        let mut g = Graph::default();
        g.port(12, 59, Some("FL"));
        g.port(13, 59, Some("FR"));
        g.port(22, 73, Some("FR"));
        g.port(8, 73, Some("FL"));
        g.playback_nodes.extend([59, 73]);
        g.port(17, 93, Some("FL"));
        g.port(32, 59, Some("FL"));
        assert!(!g.port(37, 59, Some("AUX0")));
        assert!(g.remove_ports(32));
        g.finish_registry();
        assert_eq!(g.sides.len(), 4);
        g.ports.extend([(1, (12, 8)), (2, (13, 22))]);
        let verified = |g: &Graph| {
            let mut pair = StereoPair::default();
            pair.add(g, 1, 59, 73, false);
            pair.add(g, 2, 59, 73, false);
            pair.verified()
        };
        assert!(verified(&g));
        g.remove_ports(59);
        g.playback_nodes.insert(59);
        g.finish_registry();
        assert!(!verified(&g));
        g.port(13, 59, Some("FR"));
        g.port(12, 59, Some("FL"));
        g.finish_registry();
        assert!(verified(&g));
    }

    #[test]
    fn bluetooth_transport_and_duplex_profiles_require_meaningful_properties() {
        let mut p = pw::properties::PropertiesBox::new();
        p.insert("api.bluez5.profile", " ");
        p.insert("api.bluez5.codec", "");
        p.insert("device.profile.name", "headset-head-unit");
        assert!(!bluetooth(p.dict()));
        assert!(!call_route(p.dict()));
        p.insert("device.bus", "bluetooth");
        assert!(bluetooth(p.dict()));
        assert!(call_route(p.dict()));
        for profile in ["bap-duplex", "BAP_DUPLEX", "hfp-hf", "handsfree_audio"] {
            p.insert("api.bluez5.profile", profile);
            assert!(call_route(p.dict()));
        }
        for profile in ["bap-sink", "a2dp-sink", "bap-source", "future-stereo"] {
            p.insert("api.bluez5.profile", profile);
            assert!(bluetooth(p.dict()));
            assert!(!call_route(p.dict()));
        }
    }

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
            multirate: false,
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
                    manual: None,
                    high: None,
                    instance: None,
                    meter: None,
                    auto: None,
                    codec: None,
                    call: false,
                    game: false,
                    kind,
                    running: true,
                    formats: vec![],
                    current_rate: Some(rate),
                    pcm: Pcm {
                        channels: Some(2),
                        sample: Some("F32P"),
                    },
                    incompatible: false,
                    negotiated_stereo: true,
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
        graph.ports.extend([
            (10, (78, 98)),
            (11, (79, 99)),
            (12, (57, 44)),
            (13, (61, 45)),
        ]);
        use Side::{Left, Right};
        graph.sides.extend([
            (78, (3, Left)),
            (79, (3, Right)),
            (98, (1, Left)),
            (99, (1, Right)),
            (57, (4, Left)),
            (61, (4, Right)),
            (44, (2, Left)),
            (45, (2, Right)),
            (70, (5, Left)),
            (71, (5, Right)),
        ]);
        let status = graph.snapshot();
        let out = &status["outputs"][0];
        assert_eq!(out["filter_rate_hz"], 96000);
        assert_eq!(out["rate_hz"], 48000);
        assert_eq!(out["effective_profile"], "balanced");
        assert_eq!(out["air_model_rate_hz"], Value::Null);
        assert_eq!(out["algorithmic_delay_frames"], 80);
        assert_eq!(out["streams_into_filter"], 1);
        assert_eq!(out["direct_streams"], 1);
        assert_eq!(out["active_filter_channels"], 2);
        assert_eq!(out["stream_rates_hz"], json!([44100, 48000]));
        let solo = graph.route(1, &graph.path(1, 200), false);
        assert_eq!(solo.streams, 1);
        assert_eq!(solo.source_hz, Some(44100));
        assert_eq!(solo.device_hz, Some(48000));
        graph.links.insert(15, (5, 2, true));
        assert_eq!(
            graph.route(1, &graph.path(1, 200), true),
            Route {
                wireless: true,
                device_hz: Some(48000),
                source_hz: None,
                streams: 2,
                guard: Guard::Concurrent,
            }
        );
        graph.links.remove(&15);
        graph.links.remove(&14);
        let held = |g: &Graph| g.route(1, &g.path(1, 200), false).hold();
        use hifi_curve::live::State;
        assert_eq!(held(&graph), None);
        graph.nodes.get_mut(&2).unwrap().meter = Some("future-unknown".into());
        let out = &graph.snapshot()["outputs"][0];
        assert_eq!(out["adaptive"], false);
        assert_eq!(out["air_hold"], Value::Null);
        graph.nodes.get_mut(&2).unwrap().meter = None;
        // Another direct stream on this output is legitimate. A copy of
        // an input stream invalidates the route even with distinct ports.
        graph.links.insert(31, (5, 1, true));
        assert_eq!(graph.path(1, 200).fault(), None);
        graph.links.insert(32, (4, 1, true));
        let out = &graph.snapshot()["outputs"][0];
        assert_eq!(out["filter_linked"], false);
        assert_eq!(out["link_fault"], "duplicate");
        graph.links.remove(&32);
        graph.links.remove(&31);
        for from in [1, 2, 3] {
            graph.links.insert(33, (from, 2, true));
            assert_eq!(graph.path(1, 200).fault(), Some("feedback"));
            graph.links.remove(&33);
        }
        assert_eq!(held(&graph), None);
        // An announced stereo layout and a clock can survive a missing
        // negotiated sample type. Neither endpoint alone is sufficient.
        for id in [1, 4] {
            graph.nodes.get_mut(&id).unwrap().pcm.sample = None;
            assert_eq!(held(&graph), Some(State::NoRoute));
            assert!(graph.path(1, 200).linked());
            assert!(graph.nodes[&1].eligible());
            graph.nodes.get_mut(&id).unwrap().pcm.sample = Some("S24_32BE");
            assert_eq!(held(&graph), None);
            graph.nodes.get_mut(&id).unwrap().pcm.channels = None;
            assert_eq!(held(&graph), Some(State::NoRoute));
            graph.nodes.get_mut(&id).unwrap().pcm.channels = Some(2);
            assert_eq!(held(&graph), None);
        }
        // Unique port IDs can still map the left side to the right. Check
        // both legs, including a transiently missing or reused port.
        for (a, b, parent) in [(98, 99, 1), (57, 61, 4)] {
            graph.sides.insert(a, (parent, Right));
            graph.sides.insert(b, (parent, Left));
            assert_eq!(held(&graph), Some(State::NoRoute));
            assert!(graph.path(1, 200).broken_path());
            graph.sides.insert(b, (parent, Right));
            graph.sides.remove(&a);
            assert_eq!(held(&graph), Some(State::NoRoute));
            assert!(!graph.path(1, 200).broken_path());
            graph.sides.insert(a, (739, Right));
            assert_eq!(held(&graph), Some(State::NoRoute));
            assert!(!graph.path(1, 200).broken_path());
            graph.sides.insert(a, (parent, Left));
            assert_eq!(held(&graph), None);
        }
        // A monitor of the return may be connected in parallel. Unknown
        // destinations or a second playback sink still invalidate the path.
        graph.links.insert(40, (3, 127, true));
        assert!(graph.path(1, 200).broken_path());
        graph.monitors.insert(127);
        assert_eq!(held(&graph), None);
        graph.links.insert(41, (3, 128, true));
        assert!(graph.path(1, 200).broken_path());
        graph.links.remove(&41);
        graph.monitors.remove(&127);
        assert!(graph.path(1, 200).broken_path());
        graph.links.remove(&40);
        // Check each stereo pair even while a second stream is playing.
        graph.links.insert(15, (5, 2, true));
        graph.ports.insert(15, (70, 44));
        assert!(graph.path(1, 200).broken_path());
        graph.links.insert(16, (5, 2, true));
        graph.ports.insert(16, (71, 45));
        assert!(!graph.path(1, 200).broken_path());
        graph.ports.insert(16, (71, 44));
        assert!(graph.path(1, 200).broken_path());
        graph.links.remove(&15);
        graph.links.remove(&16);
        graph.links.get_mut(&11).unwrap().2 = false;
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.links.get_mut(&11).unwrap().2 = true;
        graph.ports.extend([(10, (78, 98)), (11, (78, 99))]);
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.ports.insert(11, (79, 99));
        graph.ports.remove(&13);
        assert_eq!(held(&graph), Some(State::NoRoute));
        assert!(!graph.path(1, 200).broken_path());
        for ports in [(57, 45), (61, 44)] {
            graph.ports.insert(13, ports);
            assert_eq!(held(&graph), Some(State::NoRoute));
            assert!(graph.path(1, 200).broken_path());
        }
        graph.ports.insert(13, (61, 45));
        graph.links.get_mut(&13).unwrap().2 = false;
        assert!(graph.path(1, 200).broken_path());
        graph.nodes.get_mut(&4).unwrap().negotiated_stereo = false;
        assert!(!graph.path(1, 200).broken_path());
        graph.nodes.get_mut(&4).unwrap().pcm.channels = Some(1);
        assert!(graph.path(1, 200).broken_path());
        graph.links.get_mut(&13).unwrap().2 = true;
        assert!(!graph.path(1, 200).broken_path());
        // A real mono port has no independent left/right designation.
        graph.ports.extend([(12, (87, 44)), (13, (87, 45))]);
        assert!(!graph.path(1, 200).broken_path());
        assert_eq!(held(&graph), Some(State::NoRoute));
        for label in [Left, Right] {
            graph.sides.insert(87, (4, label));
            assert_eq!(graph.path(1, 200).fault(), None);
            assert_eq!(held(&graph), Some(State::NoRoute));
        }
        graph.sides.insert(45, (2, Left));
        assert_eq!(graph.path(1, 200).fault(), Some("stereo"));
        graph.sides.insert(45, (2, Right));
        graph.sides.remove(&87);
        graph.ports.insert(13, (87, 44));
        assert!(graph.path(1, 200).broken_path());
        graph.ports.extend([(12, (57, 44)), (13, (61, 45))]);
        graph.nodes.get_mut(&4).unwrap().pcm.channels = None;
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.nodes.get_mut(&4).unwrap().negotiated_stereo = true;
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.nodes.get_mut(&4).unwrap().pcm.channels = Some(2);
        assert_eq!(held(&graph), None);
        graph.nodes.get_mut(&4).unwrap().kind = Kind::Speech;
        assert_eq!(held(&graph), Some(State::Speech));
        graph.nodes.get_mut(&4).unwrap().kind = Kind::Relay;
        assert_eq!(held(&graph), Some(State::Indirect));
        graph.nodes.get_mut(&4).unwrap().kind = Kind::Player;
        graph.nodes.get_mut(&4).unwrap().current_rate = None;
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.nodes.get_mut(&4).unwrap().current_rate = Some(50000);
        assert_eq!(held(&graph), None);
        graph.nodes.get_mut(&1).unwrap().incompatible = true;
        assert_eq!(held(&graph), Some(State::NoRoute));
        graph.nodes.get_mut(&1).unwrap().incompatible = false;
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
        if cfg!(feature = "neural") {
            assert_eq!(out["air_model_rate_hz"], 48000);
        } else {
            assert_eq!(out["air_model_rate_hz"], Value::Null);
        }

        // One 48 kHz sink, an independent 192 kHz graph, and a 48 kHz
        // analysis branch. A build without the model must report EQ only.
        graph.nodes.get_mut(&2).unwrap().kind = Kind::Input {
            target: 200,
            mode: Profile::EqAir,
            multirate: true,
        };
        graph.nodes.get_mut(&3).unwrap().current_rate = Some(192000);
        let status = graph.snapshot();
        let out = &status["outputs"][0];
        assert_eq!(out["filter_rate_hz"], 192000);
        assert_eq!(out["rate_hz"], 48000);
        if cfg!(feature = "neural") {
            assert_eq!(out["effective_profile"], "eq-air");
            assert_eq!(out["air_model_rate_hz"], 48000);
            assert_eq!(out["algorithmic_delay_frames"], 1280);
            assert_eq!(out["film"], false);
            graph.nodes.get_mut(&2).unwrap().meter = Some("air1-aaaaaaaaaaaaaa".into());
            let status = graph.snapshot();
            let classic = &status["outputs"][0];
            assert_eq!(classic["classic_meter"], true);
            assert_eq!(classic["adaptive"], false);
            assert_eq!(classic["film"], false);
            assert_eq!(classic["algorithmic_delay_frames"], 1280);
            graph.nodes.get_mut(&2).unwrap().meter = Some("film-aaaaaaaaaaaaaa".into());
            let status = graph.snapshot();
            let film = &status["outputs"][0];
            assert_eq!(film["classic_meter"], false);
            assert_eq!(film["film"], true);
            assert_eq!(film["algorithmic_delay_frames"], 17664);
            assert_eq!(film["air_status"], Value::Null);
        } else {
            assert_eq!(out["effective_profile"], "eq");
            assert_eq!(out["air_model_rate_hz"], Value::Null);
            assert_eq!(out["algorithmic_delay_frames"], 0);
        }
    }

    #[test]
    fn wireless_outputs_without_layout_props_use_enum_format() {
        let mut graph = Graph::default();
        graph.nodes.insert(
            64,
            Endpoint {
                manual: None,
                high: None,
                instance: None,
                meter: None,
                auto: None,
                codec: Some("SBC_XQ".into()),
                call: false,
                game: false,
                kind: Kind::Output {
                    target: 789,
                    layout: Layout::InspectFormat,
                    wireless: true,
                },
                running: false,
                formats: vec![],
                current_rate: None,
                pcm: Pcm::default(),
                incompatible: false,
                negotiated_stereo: false,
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
        assert_eq!(out["bluetooth_codec"], "SBC_XQ");
        assert_eq!(out["best_high_rate_hz"], Value::Null);
    }
}
