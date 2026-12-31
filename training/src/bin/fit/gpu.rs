//! Optional Vulkan backend. Use the same data, batch order, optimizer,
//! validation code and floating-point checkpoint layout as the CPU fitter.
//! Only one batch is staged at a time, so corpus size is independent of VRAM.
use super::{BATCH, Fit, INPUT, Modifiers, OUTPUT, ROW, TARGETS, learning_rate};
use std::{future::Future, pin::pin, sync::Arc, task, thread, time::Instant};
use wgpu::{Buffer, BufferUsages as Usage, Device, Queue, util::DeviceExt};

#[cfg(test)]
#[path = "inference.rs"]
mod inference;

fn wait<T>(future: impl Future<Output = T>) -> T {
    struct Wake(thread::Thread);
    impl task::Wake for Wake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = task::Waker::from(Arc::new(Wake(thread::current())));
    let mut context = task::Context::from_waker(&waker);
    let mut f = pin!(future);
    loop {
        if let task::Poll::Ready(v) = f.as_mut().poll(&mut context) {
            return v;
        }
        thread::park();
    }
}

struct Dispatch {
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
    shape: [u32; 2],
}
impl Dispatch {
    fn new(device: &Device, code: &str, buffers: &[&Buffer], shape: [usize; 2]) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(code.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            module: &module,
            layout: None,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Self {
            pipeline,
            group,
            shape: shape.map(|v| v as u32),
        }
    }

    fn matrix(
        device: &Device,
        [m, n, k]: [usize; 3],
        ta: bool,
        tb: bool,
        buffers: &[&Buffer],
    ) -> Self {
        let store = match (ta, tb) {
            (true, false) => "y[index] = sum;",
            (false, true) => "y[index] = sum * select(1., 0.05, activation[index] < 0.);",
            (false, false) if n == OUTPUT => "y[index] = sum + b[K * N + col];",
            (false, false) => "let v = sum + b[K * N + col]; y[index] = max(v, v * 0.05);",
            _ => unreachable!(),
        };
        let code = include_str!("matmul.wgsl")
            .replace("$TA", &ta.to_string())
            .replace("$TB", &tb.to_string())
            .replace("$M", &m.to_string())
            .replace("$N", &n.to_string())
            .replace("$K", &k.to_string())
            .replace("$STORE", store);
        Self::new(device, &code, buffers, [n.div_ceil(64), m.div_ceil(64)])
    }
}

pub struct Trainer {
    device: Device,
    queue: Queue,
    input: Buffer,
    labels: Buffer,
    settings: Buffer,
    passes: Vec<Dispatch>,
    parameters: Vec<Buffer>,
    readback: Buffer,
    x: Vec<f32>,
    y: Vec<f32>,
}
fn gpu_device() -> Result<(Device, Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| format!("No Vulkan compute adapter available ({e})"))?;
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err("Only a software Vulkan device is available".into());
    }
    println!("Vulkan adapter {}", info.name);
    wait(adapter.request_device(&Default::default()))
        .map_err(|e| format!("Cannot request GPU ({e})"))
}

impl Trainer {
    pub fn new(model: &Fit, options: Modifiers) -> Result<Self, String> {
        let Modifiers {
            dropout,
            augment,
            weighted,
        } = options;
        let (device, queue) = gpu_device()?;
        let buffer = |count: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: count as u64 * 4,
                usage: Usage::COPY_DST | Usage::STORAGE,
                mapped_at_creation: false,
            })
        };
        let initial = |data: &[f32]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(data),
                usage: Usage::COPY_SRC | Usage::STORAGE,
            })
        };
        let settings = buffer(5);
        let labels = buffer(BATCH * OUTPUT);
        let states: Vec<_> = model.states.iter().map(|s| buffer(s.len())).collect();
        let deltas: Vec<_> = model.deltas.iter().map(|s| buffer(s.len())).collect();
        let mut passes = Vec::new();
        if augment {
            assert_eq!((INPUT, OUTPUT), (256, 24));
            passes.push(Dispatch::new(
                &device,
                include_str!("augment.wgsl"),
                &[&states[0], &labels, &settings],
                [BATCH, 1],
            ));
        }
        let mut parameters = Vec::new();
        for (i, layer) in model.layers.iter().enumerate() {
            let w = initial(&layer.w);
            passes.push(Dispatch::matrix(
                &device,
                [BATCH, layer.outputs, layer.cols],
                false,
                false,
                &[&states[i], &w, &states[i + 1]],
            ));
            parameters.extend([w, initial(&layer.m), initial(&layer.v)]);
            if dropout && layer.outputs != OUTPUT {
                passes.push(Dispatch::new(
                    &device,
                    &include_str!("dropout.wgsl")
                        .replace("$SALT", &format!("{}u", i * BATCH * layer.outputs)),
                    &[&states[i + 1], &settings],
                    [(BATCH * layer.outputs).div_ceil(128), 1],
                ));
            }
        }
        passes.push(Dispatch::new(
            &device,
            &include_str!("loss.wgsl")
                .replace("$BANDS", &TARGETS.to_string())
                .replace("$WEIGHTED", &weighted.to_string()),
            &[
                states.last().unwrap(),
                &labels,
                deltas.last().unwrap(),
                &settings,
            ],
            [(BATCH * TARGETS).div_ceil(128), 1],
        ));
        for (i, layer) in model.layers.iter().enumerate().rev() {
            let (c, d) = (layer.cols, layer.outputs);
            let [w, m, v] = &parameters.as_chunks::<3>().0[i];
            let grad = buffer(layer.w.len());
            if i != 0 {
                passes.push(Dispatch::matrix(
                    &device,
                    [BATCH, c, d],
                    false,
                    true,
                    &[&deltas[i + 1], w, &deltas[i], &states[i]],
                ));
                if dropout {
                    passes.push(Dispatch::new(
                        &device,
                        &include_str!("dropout.wgsl")
                            .replace("$SALT", &format!("{}u", (i - 1) * BATCH * c)),
                        &[&deltas[i], &settings],
                        [(BATCH * c).div_ceil(128), 1],
                    ));
                }
            }
            passes.push(Dispatch::matrix(
                &device,
                [c + 1, d, BATCH],
                true,
                false,
                &[&states[i], &deltas[i + 1], &grad],
            ));
            passes.push(Dispatch::new(
                &device,
                include_str!("adam.wgsl"),
                &[w, &grad, m, v, &settings],
                [layer.w.len().div_ceil(128), 1],
            ));
        }
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: parameters.iter().map(Buffer::size).sum(),
            usage: Usage::MAP_READ | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            device,
            queue,
            input: states[0].clone(),
            labels,
            settings,
            passes,
            parameters,
            readback,
            x: vec![0.; BATCH * INPUT],
            y: vec![0.; BATCH * OUTPUT],
        })
    }

    pub fn step(&mut self, data: &[[f32; ROW]], indices: &[usize], step: usize, lr: f32) {
        let n = indices.len();
        for (j, &i) in indices.iter().enumerate() {
            self.x[j * INPUT..][..INPUT].copy_from_slice(&data[i][..INPUT]);
            self.y[j * OUTPUT..][..OUTPUT].copy_from_slice(&data[i][INPUT..]);
        }
        let cfg = [
            n as f32,
            1. / n as f32,
            learning_rate(lr, step),
            lr * 0.01,
            step as f32,
        ];
        self.queue
            .write_buffer(&self.settings, 0, bytemuck::cast_slice(&cfg));
        self.queue
            .write_buffer(&self.input, 0, bytemuck::cast_slice(&self.x[..n * INPUT]));
        self.queue
            .write_buffer(&self.labels, 0, bytemuck::cast_slice(&self.y[..n * OUTPUT]));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            for d in &self.passes {
                pass.set_pipeline(&d.pipeline);
                pass.set_bind_group(0, &d.group, &[]);
                pass.dispatch_workgroups(d.shape[0], d.shape[1], 1);
            }
        }
        self.queue.submit([encoder.finish()]);
        // Bound in-flight work, including the staging buffers, on slower GPUs.
        if step.is_multiple_of(32) {
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
        }
    }

    pub fn download(&self, model: &mut Fit) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut offset = 0;
        for buf in &self.parameters {
            encoder.copy_buffer_to_buffer(buf, 0, &self.readback, offset, buf.size());
            offset += buf.size();
        }
        self.queue.submit([encoder.finish()]);
        let view = self.readback.slice(..);
        view.map_async(wgpu::MapMode::Read, |r| r.expect("read trained parameters"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        {
            let bytes = view.get_mapped_range().expect("mapped parameters");
            let mut src: &[f32] = bytemuck::cast_slice(&bytes);
            for l in &mut model.layers {
                for dst in [&mut l.w, &mut l.m, &mut l.v] {
                    let n = dst.len();
                    dst.copy_from_slice(&src[..n]);
                    src = &src[n..];
                }
            }
            assert!(src.is_empty());
        }
        self.readback.unmap();
    }
}

// Keep timing probes out of the optimization history. The last step in
// each window fences the queue, so we measure dispatch plus GPU execution.
pub fn faster(train: &[[f32; ROW]], linear: bool, options: Modifiers) -> bool {
    const STEPS: usize = 32;
    let mut cpu = Fit::new(linear);
    let mut gpu = match Trainer::new(&cpu, options) {
        Ok(gpu) => gpu,
        Err(reason) => {
            println!("{reason}. Using the CPU.");
            return false;
        }
    };
    let mut rng = super::Rng(super::SEED);
    let ids: Vec<_> = (0..STEPS * BATCH)
        .map(|_| rng.next() as usize % train.len())
        .collect();
    let measure = |run: &mut dyn FnMut(&[usize], usize)| {
        let mut timings = [0.; 3];
        for block in 0..=timings.len() {
            let start = Instant::now();
            for (i, batch) in ids.as_chunks::<BATCH>().0.iter().enumerate() {
                run(batch, block * STEPS + i + 1);
            }
            if block > 0 {
                timings[block - 1] = start.elapsed().as_secs_f64() * 1e3 / STEPS as f64;
            }
        }
        timings.sort_by(f64::total_cmp);
        timings[1]
    };
    let host = measure(&mut |batch, step| cpu.step(train, batch, step, 0.0001, options));
    let device = measure(&mut |batch, step| gpu.step(train, batch, step, 0.0001));
    gpu.download(&mut cpu);
    if !cpu.layers.iter().flat_map(|l| &l.w).all(|v| v.is_finite()) {
        println!("Non-finite GPU result during the speed test. Using the CPU.");
        return false;
    }
    println!("Measured ms/batch CPU {host:.3}, Vulkan {device:.3}");
    device < host
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a hardware Vulkan adapter"]
    fn gpu_and_cpu_steps_agree() {
        let mut rng = super::super::Rng(1731);
        let data: Vec<[f32; ROW]> = (0..BATCH)
            .map(|_| {
                std::array::from_fn(|i| {
                    let v = rng.symmetric();
                    if i >= INPUT + TARGETS {
                        (v + 1.) * 0.5
                    } else {
                        v
                    }
                })
            })
            .collect();
        for options in [
            Modifiers::default(),
            Modifiers {
                dropout: true,
                augment: false,
                weighted: false,
            },
            Modifiers {
                dropout: true,
                augment: true,
                weighted: false,
            },
            Modifiers {
                dropout: true,
                augment: true,
                weighted: true,
            },
        ] {
            let mut cpu = Fit::new(false);
            let mut on_gpu = Fit::new(false);
            let mut gpu = Trainer::new(&on_gpu, options).unwrap();
            for (step, n) in [(1, BATCH), (2, 403), (3, 1)] {
                let ids: Vec<_> = (0..n).collect();
                gpu.step(&data, &ids, step, 0.00001);
                cpu.step(&data, &ids, step, 0.00001, options);
                gpu.download(&mut on_gpu);
                for (a, b) in cpu.layers.iter().zip(&on_gpu.layers) {
                    for (x, y) in [(&a.w, &b.w), (&a.m, &b.m), (&a.v, &b.v)] {
                        let max = x
                            .iter()
                            .zip(y)
                            .map(|(p, q)| (p - q).abs())
                            .fold(0., f32::max);
                        assert!(
                            y.iter().all(|f| f.is_finite()) && max < 0.00005,
                            "step {step} delta {max}"
                        );
                    }
                }
            }
        }
    }
}
