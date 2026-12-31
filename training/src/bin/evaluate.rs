//! Render whole tracks with exactly the live overlap, delay and stereo policy.
//! Compare the learned residual *before* EQ and the common overflow guard.
use air_training::{CASES, Track, alignment, metric::measure, read, tracks};
use hifi_curve::{
    adaptive::{Network, WIDE, parameter_count},
    live::{Route, State},
    neural::{HOP, N, Stream},
};
use rayon::prelude::*;
use std::{env, fs, path::Path, sync::Arc};

fn evaluate(
    root: &Path,
    t: &Track,
    model: Option<&Arc<Network>>,
    ahead: bool,
    film: bool,
) -> Vec<String> {
    air_training::pair_key(root, t);
    let clean = read(root, &t.id, "clean");
    let mut rows = Vec::new();
    for &case in CASES {
        let damaged = read(root, &t.id, case);
        let (lag, corr) = alignment(&clean, &damaged);
        let size = damaged.len().min(clean.len());
        let mut stream = model.map_or_else(Stream::default, |m| {
            if film {
                Stream::film(Some(size))
            } else if ahead {
                Stream::lookahead(m.clone())
            } else {
                Stream::adaptive(m.clone())
            }
        });
        let delay = stream.latency();
        stream.set_route(Route {
            source_hz: Some(48000),
            streams: 1,
            wireless: false,
            device_hz: Some(48000),
            ..Route::default()
        });
        let mut wet = Vec::with_capacity(size);
        let mut active = 0;
        let mut edges = Vec::new();
        // A file's decoded tail may outlast the reference. Keep it for
        // first-stage analysis, then pad the second stage at the common end.
        let input = if film { &damaged[..] } else { &damaged[..size] };
        for (i, x) in input
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.; 2], delay))
            .take(size + delay)
            .enumerate()
        {
            let v = stream.push(x);
            if i >= delay {
                wet.push(v);
            }
            // Film counts complete output hops. Other renderers report
            // activity while calculating the next output.
            let start = if film { delay } else { delay - N };
            if (start..size + start).contains(&i)
                && (i + 1 - start).is_multiple_of(HOP)
                && let Some(report) = stream.report()
            {
                active += usize::from(report.state == State::Extending);
                if let Some(edge) = report.edge_hz {
                    edges.push(edge);
                }
            }
        }
        edges.sort_unstable();
        let activity = model.map_or(String::new(), |_| {
            format!("{:.2}", 100. * (active * HOP) as f64 / size as f64)
        });
        let edge = edges.get(edges.len() / 2).copied().unwrap_or(0);
        let result = measure(&clean[..size], &damaged[..size], &wet);
        rows.push(format!(
            "{},{},{case},{size},{lag},{corr:.4},{edge},{activity},{result}",
            t.split, t.id
        ));
    }
    rows
}

fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        (args.len() == 5
            || (args.len() == 6
                && matches!(args[5].as_str(), "--linear" | "--ahead")
                && !matches!(args[4].as_str(), "bundled" | "classic" | "film")))
            && matches!(args[3].as_str(), "dev" | "test" | "reserve" | "audit"),
        "evaluate MANIFEST WORKDIR SPLIT bundled|classic|film|CHECKPOINT [--linear|--ahead]"
    );
    let manifest = tracks(Path::new(&args[1]));
    let root = Path::new(&args[2]);
    let model = match args[4].as_str() {
        "classic" => None,
        "bundled" | "film" => Some(Network::bundled()),
        file => {
            let bytes = fs::read(file).unwrap();
            let weights = if args.get(5).is_some_and(|s| s == "--linear") {
                Network::decode_linear(&bytes)
            } else if bytes.len() == 4 * parameter_count(WIDE) {
                Network::decode_wide(&bytes)
            } else {
                Network::decode(&bytes)
            };
            Some(Arc::new(weights.unwrap()))
        }
    };
    let ahead = args.get(5).is_some_and(|s| s == "--ahead");
    let items: Vec<_> = manifest.iter().filter(|t| t.split == args[3]).collect();
    assert!(!items.is_empty());
    println!("{}", air_training::CSV_HEADER);
    let rows: Vec<_> = items
        .par_iter()
        .map(|t| evaluate(root, t, model.as_ref(), ahead, args[4] == "film"))
        .collect();
    for row in rows.into_iter().flatten() {
        println!("{row}");
    }
}
