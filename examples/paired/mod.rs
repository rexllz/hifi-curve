//! The trainer and predictor comparison use exactly the same examples.
use hifi_curve::neural::*;
use std::fs;
pub fn tracks(part: &str) -> impl Iterator<Item = &'static str> + '_ {
    (if part == "holdout" {
        include_str!("../../model/holdout.txt")
    } else if part == "audit" {
        include_str!("../../model/unseen.txt")
    } else {
        include_str!("../../model/sources.txt")
    })
    .lines()
    .filter_map(move |line| {
        let mut f = line.split_whitespace();
        (f.next() == Some(part)).then(|| f.next().unwrap())
    })
}
pub fn read_pcm(name: &str) -> Vec<Stereo> {
    let bytes = fs::read(name).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(bytes.len().is_multiple_of(8));
    let samples: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            [
                f32::from_le_bytes(b[..4].try_into().unwrap()),
                f32::from_le_bytes(b[4..].try_into().unwrap()),
            ]
        })
        .collect();
    assert!(samples.iter().flatten().all(|x| x.is_finite()));
    samples
}
pub fn pcm(id: &str, kind: &str) -> Vec<Stereo> {
    read_pcm(&format!("pairs/{id}-{kind}.pcm"))
}
pub struct Example {
    pub x: Features,
    pub y: Output,
}
pub fn examples(part: &str) -> Vec<Example> {
    let mut fft = Stft::default();
    let mut result = vec![];
    for id in tracks(part) {
        let clean = pcm(id, "clean");
        let energy: Vec<_> = clean
            .windows(N)
            .step_by(HOP)
            .map(|w| band_energy(&fft.analyze(w)))
            .collect();
        for kind in ["clean", "aac64", "aac96", "aac160"] {
            let mut prev = None;
            let source = pcm(id, kind);
            for (w, a) in source.windows(N).step_by(HOP).zip(&energy) {
                let z = fft.analyze(w);
                let p = band_energy(&z);
                let x = features(&z, &p, &mut prev);
                if total(a) > FLOOR && total(&p) > FLOOR {
                    result.push(Example {
                        x,
                        y: target(a, &p),
                    });
                }
            }
        }
    }
    result
}
