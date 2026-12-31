//! Two anonymous words in a private, per-worker runtime file. The first is
//! written by the graph observer and the second by the audio callback. No
//! samples, application names, device IDs or history are stored here.
pub use crate::runtime::runtime;
use crate::{
    live::{Report, Route},
    live_eq::Session,
    runtime::{Words, open_private},
};
use std::{fs::File, io, os::unix::fs::FileExt, path::Path, sync::atomic::Ordering};
use tempfile::NamedTempFile;

pub const ENV: &str = "HIFI_CURVE_AIR_METER";
const PREFIX: &str = "air2-";
// One renderer per private meter. An old worker rejects this prefix rather
// than silently running the five-millisecond model under a long-delay label.
const FILM_PREFIX: &str = "film-";
const CLASSIC_PREFIX: &str = "air1-";
const EQ_PREFIX: &str = "eq-";
// These two bits in the existing report word were zero on earlier workers.
// The low 32 bits keep their Air meaning, including the absent-report value.
const GUARD_AVAILABLE: u64 = 1 << 32;
const GUARD_RECENT: u64 = 1 << 33;
// Bits 34..54 carry the top 20 bits of a positive f32 power ratio
// (sign, exponent and 11 mantissa bits). Zero also covers older plugins.
// Truncation changes a normal reading by less than 0.003 dB. Only the
// non-real-time reader takes a logarithm.
const POWER: u32 = 34;
const DROP_BITS: u32 = 32 - (REV - POWER);

fn pack_ratio(power: Option<f32>) -> u64 {
    power
        .filter(|p| p.is_normal() && *p > 0.)
        .map_or(0, |p| u64::from(p.to_bits() >> DROP_BITS) << POWER)
}

fn read_tenths(report: u64) -> Option<i16> {
    let ratio = f32::from_bits((((report & DATA) >> POWER) as u32) << DROP_BITS);
    (ratio.is_normal() && ratio > 0.).then(|| (100. * ratio.log10()).round() as i16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub route: Route,
    pub air: Option<Report>,
    pub peak_guard_recent: Option<bool>,
    pub addition_tenths_db: Option<i16>,
}
const RANDOM: usize = 14;
const REV: u32 = 54;
const DATA: u64 = (1 << REV) - 1;
const ROUTE: usize = 0;
const REPORT: usize = 1;
const SIZE: usize = Words::<2>::SIZE;

/// The callback must tag its result with the graph it actually processed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

impl Ticket {
    pub fn route(self) -> Route {
        Route::decode(self.0)
    }
}

// Old plugins reject the new prefix. A preview must never accept a
// curve change that a worker cannot follow.
fn tagged(name: &str) -> Option<(Session, &str)> {
    let (id, tail) = name.strip_prefix("live-")?.split_once('-')?;
    Some((Session::parse(id)?, tail))
}
pub fn session(name: &str) -> Option<Session> {
    let (id, tail) = tagged(name)?;
    [EQ_PREFIX, CLASSIC_PREFIX, PREFIX, FILM_PREFIX]
        .iter()
        .any(|p| valid_suffix(tail, p))
        .then_some(id)
}

fn valid(name: &str, prefix: &str) -> bool {
    valid_suffix(tagged(name).map_or(name, |(_, s)| s), prefix)
}

fn valid_suffix(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|s| s.len() == RANDOM && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn is_film(name: &str) -> bool {
    valid(name, FILM_PREFIX)
}

pub fn is_air(name: &str) -> bool {
    valid(name, PREFIX) || is_film(name) || is_classic(name)
}

pub fn is_classic(name: &str) -> bool {
    valid(name, CLASSIC_PREFIX)
}

pub fn is_eq(name: &str) -> bool {
    valid(name, EQ_PREFIX)
}

fn open(dir: &Path, name: &str, write: bool) -> io::Result<File> {
    if !is_air(name) && !is_eq(name) {
        return Err(io::Error::other("invalid meter name"));
    }
    open_private(&dir.join(name), SIZE, write)
}

pub struct Meter(Words<2>);

impl Meter {
    fn map(file: &File) -> io::Result<Self> {
        Words::map(file).map(Self)
    }
    pub fn create(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_for(dir, route, false)
    }
    pub fn create_for(dir: &Path, route: Route, film: bool) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, if film { FILM_PREFIX } else { PREFIX })
    }
    pub fn create_classic(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, CLASSIC_PREFIX)
    }
    pub fn create_eq(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, EQ_PREFIX)
    }
    pub fn create_live(
        dir: &Path,
        route: Route,
        id: Session,
        air: bool,
        adaptive: bool,
        film: bool,
    ) -> io::Result<(NamedTempFile, Self)> {
        let prefix = if !air {
            EQ_PREFIX
        } else if film {
            FILM_PREFIX
        } else if adaptive {
            PREFIX
        } else {
            CLASSIC_PREFIX
        };
        Self::create_named(dir, route, &format!("live-{}-{prefix}", id.name()))
    }
    fn create_named(dir: &Path, route: Route, prefix: &str) -> io::Result<(NamedTempFile, Self)> {
        let file = tempfile::Builder::new()
            .prefix(prefix)
            .rand_bytes(RANDOM)
            .tempfile_in(dir)?;
        file.as_file().set_len(SIZE as u64)?;
        let meter = Self::map(file.as_file())?;
        meter.set_route(route, true);
        meter.publish(meter.ticket(), None);
        Ok((file, meter))
    }
    pub fn connect(name: &str) -> io::Result<Self> {
        let meter = Self::map(&open(&runtime()?, name, true)?)?;
        // Touch the page at setup, before the audio callback.
        meter.ticket();
        Ok(meter)
    }
    pub fn ticket(&self) -> Ticket {
        Ticket(self.0.get()[ROUTE].load(Ordering::Acquire))
    }
    pub fn set_route(&self, route: Route, new_stream: bool) {
        let old = self.ticket().0;
        let data = route.encode();
        if new_stream || old & DATA != data {
            let rev = old.wrapping_add(1 << REV) & !DATA;
            self.0.get()[ROUTE].store(rev | data, Ordering::Release);
        }
    }
    pub fn publish(&self, ticket: Ticket, report: Option<Report>) {
        self.publish_reading(ticket, report, None, None)
    }
    pub(crate) fn publish_reading(
        &self,
        ticket: Ticket,
        report: Option<Report>,
        peak: Option<bool>,
        addition: Option<f32>,
    ) {
        let flag = match peak {
            None => 0,
            Some(false) => GUARD_AVAILABLE,
            Some(true) => GUARD_AVAILABLE | GUARD_RECENT,
        };
        let data = u64::from(report.map_or(u32::MAX, Report::encode))
            | flag
            | pack_ratio(report.and(addition));
        self.0.get()[REPORT].store(ticket.0 & !DATA | data, Ordering::Release);
    }
    pub fn snapshot(dir: &Path, name: &str) -> io::Result<(Route, Option<Report>)> {
        let reading = Self::reading(dir, name)?;
        Ok((reading.route, reading.air))
    }
    pub fn reading(dir: &Path, name: &str) -> io::Result<Reading> {
        // Never map a path obtained from a remote graph property. A status
        // read is outside real time. Reject a late result after a route
        // change, even when both sources have the same nominal sample rate.
        let mut bytes = [0; SIZE];
        let file = open(dir, name, false)?;
        file.read_exact_at(&mut bytes, 0)?;
        let (a, tail) = bytes.split_first_chunk::<8>().unwrap();
        let route = u64::from_ne_bytes(*a);
        let report = u64::from_ne_bytes(tail.try_into().unwrap());
        let mut check = [0; 8];
        file.read_exact_at(&mut check, 0)?;
        let current = *a == check && (route ^ report) & !DATA == 0;
        let air = current.then(|| Report::decode(report as u32)).flatten();
        Ok(Reading {
            route: Route::decode(route),
            air,
            addition_tenths_db: air.and_then(|_| read_tenths(report)),
            peak_guard_recent: (current && report & GUARD_AVAILABLE != 0)
                .then_some(report & GUARD_RECENT != 0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addition_levels_leave_route_guard_and_activity_bits_alone() {
        let others = (!DATA) | GUARD_RECENT | GUARD_AVAILABLE | 0x7fffffff;
        assert_eq!(read_tenths(others), None);
        for ratio in [0., -1., f32::INFINITY, f32::NAN] {
            assert_eq!(pack_ratio(Some(ratio)), 0);
        }
        for i in -1200..600 {
            let ratio = 10f32.powf(i as f32 / 100.);
            let encoded = pack_ratio(Some(ratio));
            assert_eq!(encoded & others, 0);
            assert_eq!(read_tenths(encoded | others), Some(i));
        }
    }

    #[test]
    fn live_tags_preserve_the_renderer_and_reject_arbitrary_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let id = Session::fresh();
        for (air, adaptive, film) in [
            (false, false, false),
            (true, false, false),
            (true, true, false),
            (true, true, true),
        ] {
            let (file, _meter) =
                Meter::create_live(dir, Route::default(), id, air, adaptive, film).unwrap();
            let name = file.path().file_name().unwrap().to_str().unwrap();
            assert_eq!(session(name), Some(id));
            assert_eq!(is_eq(name), !air);
            assert_eq!(is_classic(name), air && !adaptive);
            assert_eq!(is_air(name), air);
            assert_eq!(is_film(name), film);
            assert!(Meter::reading(dir, name).is_ok());
            for bad in [
                format!("live-{}-{name}", id.name()),
                format!("{name}/.."),
                name.replace(&id.name(), "../"),
            ] {
                assert!(session(&bad).is_none());
                assert!(Meter::reading(dir, &bad).is_err());
            }
        }
    }
    #[test]
    fn guard_flag_is_separate_from_air_and_expires_across_streams() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for (file, meter) in [
            Meter::create_eq(dir, Route::default()).unwrap(),
            Meter::create(dir, Route::default()).unwrap(),
        ] {
            assert_eq!(file.as_file().metadata().unwrap().len(), 16);
            let name = file.path().file_name().unwrap().to_str().unwrap();
            let air = (!is_eq(name)).then(Report::default);
            let ticket = meter.ticket();
            meter.publish(ticket, air);
            assert_eq!(Meter::reading(dir, name).unwrap().peak_guard_recent, None);
            for flag in [false, true] {
                meter.publish_reading(ticket, air, Some(flag), Some(0.001));
                let r = Meter::reading(dir, name).unwrap();
                assert_eq!(r.addition_tenths_db, air.map(|_| -300));
                assert_eq!(r.peak_guard_recent, Some(flag));
                assert_eq!(r.air, air);
            }
            meter.set_route(Route::default(), true);
            meter.publish_reading(ticket, air, Some(true), Some(0.5));
            assert_eq!(Meter::reading(dir, name).unwrap().addition_tenths_db, None);
            let r = Meter::reading(dir, name).unwrap();
            assert!(r.air.is_none() && r.peak_guard_recent.is_none());
        }
    }

    #[test]
    fn classic_meter_never_implies_an_adaptive_renderer() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, meter) = Meter::create_classic(dir, Route::default()).unwrap();
        let name = file.path().file_name().unwrap().to_str().unwrap();
        assert!(is_classic(name));
        assert!(!is_film(name) && !valid(name, PREFIX));
        for bad in [
            format!("../{name}"),
            format!("{name}x"),
            "air1-aaaaaaaaaaaaa/".into(),
        ] {
            assert!(!is_classic(&bad));
            assert!(Meter::snapshot(dir, &bad).is_err());
        }
        assert_eq!(
            Meter::snapshot(dir, name).unwrap(),
            (meter.ticket().route(), None)
        );
    }
    #[test]
    fn film_uses_a_distinct_strictly_validated_meter() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, meter) = Meter::create_for(dir, Route::default(), true).unwrap();
        let name = file.path().file_name().unwrap().to_str().unwrap();
        assert!(is_film(name));
        assert!(!valid(name, PREFIX));
        assert!(!is_film("film-aaaaaaaaaaaaa/"));
        assert!(!is_film(&format!("{name}x")));
        assert!(!is_film(&format!("../{name}")));
        assert_eq!(
            Meter::snapshot(dir, name).unwrap(),
            (meter.ticket().route(), None)
        );
    }

    #[test]
    fn two_way_snapshot_is_private_and_transient() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let (file, host) = Meter::create(dir, Route::default()).unwrap();
        let name = file
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let audio = Meter::map(&open(dir, &name, true).unwrap()).unwrap();
        assert_eq!(Meter::snapshot(dir, &name).unwrap().1, None);
        let route = Route {
            streams: 2,
            device_hz: Some(44100),
            ..Route::default()
        };
        host.set_route(route, false);
        let ticket = audio.ticket();
        assert_eq!(ticket.route(), route);
        let report = Report {
            activity_percent: 75,
            ..Report::default()
        };
        audio.publish(ticket, Some(report));
        host.set_route(route, false);
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, Some(report)));
        host.set_route(route, true);
        audio.publish(ticket, Some(report));
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, None));
        audio.publish(audio.ticket(), None);
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, None));
        assert!(Meter::snapshot(dir, "../test").is_err());
        let alias = "air2-aaaaaaaaaaaaaa";
        std::os::unix::fs::symlink(file.path(), dir.join(alias)).unwrap();
        assert!(Meter::snapshot(dir, alias).is_err());
        drop(file);
        assert!(Meter::snapshot(dir, &name).is_err());
        assert_eq!(audio.ticket().route(), route);
    }
}
