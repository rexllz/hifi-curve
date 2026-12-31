//! Compare time to a usable prediction for a single live analysis hop.
//! This diagnostic is test-only. Never wait on a GPU in an audio callback.
use super::{Dispatch, Usage, gpu_device};
use hifi_curve::adaptive::{Features, INPUT, Network, OUTPUT, Predictions, WIDTH};
use std::{hint::black_box, time::Instant};
use wgpu::util::DeviceExt;

const WARM: usize = 256;
const HOPS: usize = 4096;
const BUDGET_US: f64 = 2500.;

fn measure(
    name: &str,
    inputs: &[Features],
    predict: impl Fn(&Features) -> Predictions,
) -> Vec<Predictions> {
    let mut results = Vec::with_capacity(inputs.len());
    let mut times = Vec::with_capacity(HOPS);
    for (i, input) in inputs.iter().enumerate() {
        let start = Instant::now();
        let y = black_box(predict(black_box(input)));
        let us = start.elapsed().as_secs_f64() * 1e6;
        results.push(y);
        if i >= WARM {
            times.push(us);
        }
    }
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let late = times.iter().filter(|&&t| t > BUDGET_US).count();
    println!(
        "{name},{HOPS},{mean:.3},{:.3},{:.3},{:.3},{:.3},{late}",
        times[HOPS / 2],
        times[HOPS * 99 / 100],
        times[HOPS * 999 / 1000],
        times[HOPS - 1]
    );
    results
}

#[test]
#[ignore = "requires a hardware Vulkan adapter and an idle host"]
fn single_hop_latency() {
    let network = Network::bundled();
    let (device, queue) = gpu_device().unwrap();
    let buffer = |n: usize, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (n * 4) as u64,
            usage,
            mapped_at_creation: false,
        })
    };
    let input = buffer(INPUT, Usage::COPY_DST | Usage::STORAGE);
    let readback = buffer(OUTPUT, Usage::COPY_DST | Usage::MAP_READ);
    let mut src = input.clone();
    let mut bytes = &include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../model/adaptive/large.f32le"
    ))[..];
    let mut passes = Vec::new();
    for pair in [INPUT, WIDTH, WIDTH, WIDTH, OUTPUT].windows(2) {
        let (k, n) = (pair[0], pair[1]);
        assert!(n.is_multiple_of(8));
        let (weights, tail) = bytes.split_at((k + 1) * n * 4);
        bytes = tail;
        let w = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: weights,
            usage: Usage::STORAGE,
        });
        let dst = buffer(n, Usage::STORAGE | Usage::COPY_SRC);
        let code = include_str!("inference.wgsl")
            .replace("$K", &k.to_string())
            .replace("$N", &n.to_string())
            .replace("$HIDDEN", &(n != OUTPUT).to_string());
        passes.push(Dispatch::new(&device, &code, &[&src, &w, &dst], [n / 8, 1]));
        src = dst;
    }
    assert!(bytes.is_empty());
    let mut rng = super::super::Rng(945671);
    let inputs: Vec<Features> = (0..WARM + HOPS)
        .map(|_| std::array::from_fn(|_| rng.symmetric()))
        .collect();
    println!("backend,hops,mean_us,p50_us,p99_us,p999_us,max_us,over_2500_us");
    let cpu = measure("cpu", &inputs, |x| network.predict(x));
    let gpu = measure("vulkan", &inputs, |x| {
        queue.write_buffer(&input, 0, bytemuck::cast_slice(x));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            for d in &passes {
                pass.set_pipeline(&d.pipeline);
                pass.set_bind_group(0, &d.group, &[]);
                pass.dispatch_workgroups(d.shape[0], 1, 1);
            }
        }
        encoder.copy_buffer_to_buffer(&src, 0, &readback, 0, readback.size());
        queue.submit([encoder.finish()]);
        let view = readback.slice(..);
        view.map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mut y = [0.; OUTPUT];
        {
            let bytes = view.get_mapped_range().unwrap();
            y.copy_from_slice(bytemuck::cast_slice(&bytes));
        }
        readback.unmap();
        y
    });
    let mut maximum = 0f32;
    for (a, b) in cpu.as_flattened().iter().zip(gpu.as_flattened()) {
        assert!(a.is_finite() && b.is_finite());
        maximum = maximum.max((a - b).abs());
    }
    println!("max raw output difference {maximum:.8}");
    assert!(maximum < 0.001);
}
