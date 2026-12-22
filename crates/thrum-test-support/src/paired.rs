//! What an engine program needs to be timed in turns with another build: an offscreen output, one
//! frame drawn and waited for, and a fixed amount of added GPU work to prove the timing with.
//!
//! The messages themselves are `thrum_bench::paired::exchange`; `docs/PAIRED-TIMING.md` joins the two.

use std::time::Duration;

use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    contribution::{
        ContributionFrame, ContributionPasses, EffectAccess, EffectCadence, EffectGraph,
        EffectPass, SceneContribution, SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    present::SurfaceProfile,
    runtime::{
        AdvancedFrame, FrameConfig, FrameError, FrameHost, FrameSample, FrameWorld, SceneSource,
        SurfaceOutput,
    },
    synthetic::RenderScale,
};

/// Longest wait for one frame's completion before the program gives up on it.
const FRAME_DEADLINE: Duration = Duration::from_secs(20);

/// An offscreen output on the engine's own Metal device.
pub struct Stage {
    /// The opened device, whose recipe follows `THRUM_RECIPE`.
    pub opened: OpenedDevice,
    /// What the output looks like to a host.
    pub profile: SurfaceProfile,
    view: wgpu::TextureView,
}

impl Stage {
    /// Open the device and an output of `extent` pixels in `format`.
    ///
    /// # Errors
    /// No Metal device, or one the engine refuses.
    pub async fn open(extent: [u32; 2], format: wgpu::TextureFormat) -> Result<Self, String> {
        let gpu = crate::gpu("paired timing", Some(wgpu::Backend::Metal)).ok_or("no Metal GPU")?;
        let opened = DeviceRecipe::default()
            .open_admitted(&gpu.instance, &gpu.adapter)
            .await
            .map_err(|error| error.to_string())?;
        let output = opened.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("paired timing output"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Ok(Self {
            view: output.create_view(&wgpu::TextureViewDescriptor::default()),
            opened,
            profile: SurfaceProfile { format, extent },
        })
    }

    /// The configuration of a host that draws to this output.
    #[must_use]
    pub fn config(&self) -> FrameConfig {
        FrameConfig {
            render_extent: self.profile.extent,
            surface: Some(self.profile),
        }
    }

    /// The output, as a host draws to it.
    #[must_use]
    pub fn surface(&self) -> SurfaceOutput<'_> {
        SurfaceOutput {
            view: &self.view,
            extent: self.profile.extent,
        }
    }

    /// Draw one frame at `now` and return once the GPU has finished with it.
    ///
    /// # Errors
    /// A frame that was skipped, refused, faulted, or came back without its GPU time.
    pub fn draw<W: FrameWorld, V: SceneSource<W::Page>>(
        &self,
        host: &mut FrameHost<W, V>,
        now: Duration,
    ) -> Result<Drawn, String> {
        let report = host
            .drive(now, Some(&self.surface()))
            .map_err(|error| error.to_string())?;
        if !report.submitted || !report.surface_presented || report.dropped_view {
            return Err(format!("the frame at {now:?} was not drawn"));
        }
        let begun = std::time::Instant::now();
        let sample = loop {
            self.opened
                .device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|error| error.to_string())?;
            if let Some(sample) = host.poll_completed().map_err(|error| error.to_string())? {
                break sample;
            }
            if begun.elapsed() > FRAME_DEADLINE {
                return Err(format!("the frame at {now:?} did not complete"));
            }
            std::thread::yield_now();
        };
        if let Some(error) = host.contribution_error() {
            return Err(error.to_owned());
        }
        if host.pending_frames() != 0 {
            return Err("another frame is still in flight".to_owned());
        }
        let gpu_ms = sample
            .gpu_pass_ns
            .as_ref()
            .and_then(thrum_render::timing::SceneGpuTimings::timed_pass_span_nanoseconds)
            .filter(|_| !sample.timing_fault)
            .ok_or_else(|| format!("the frame at {now:?} came back without its GPU time"))?
            / 1.0e6;
        Ok(Drawn { sample, gpu_ms })
    }
}

/// A frame the GPU has finished with.
pub struct Drawn {
    /// The host's own record of the frame.
    pub sample: FrameSample,
    /// Whole-frame GPU time in milliseconds, from the first timed pass to the end of the output.
    pub gpu_ms: f64,
}

impl Drawn {
    /// Processor time the render owner took for the frame, in milliseconds. It leaves out the
    /// world's ticks and the wait for the GPU.
    #[must_use]
    pub fn cpu_ms(&self) -> f64 {
        self.sample.render_cpu.as_secs_f64() * 1.0e3
    }
}

/// The render scale that draws at `percent` of the output on each axis.
///
/// # Errors
/// A percentage the engine has no scale for.
pub fn scale(percent: u32) -> Result<RenderScale, String> {
    RenderScale::STEPS
        .into_iter()
        .find(|scale| scale.percent() == percent)
        .ok_or_else(|| format!("no render scale draws at {percent}%"))
}

/// Host time in the middle of a tick of the engine's 60 Hz clock.
#[must_use]
pub fn mid_tick(tick: u64) -> Duration {
    Duration::from_nanos((2 * tick + 1) * 1_000_000_000 / 120)
}

/// Run the world's ticks up to and including `tick` without drawing them, so a walk that shows
/// every few ticks still simulates each one.
///
/// # Errors
/// A clock or simulation fault.
pub fn run_ticks<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &mut FrameHost<W, V>,
    ticks: std::ops::RangeInclusive<u64>,
) -> Result<(), FrameError> {
    for tick in ticks {
        // Dropping an advanced frame skips only its picture.
        let advanced: AdvancedFrame<'_, W, V> = host.advance(mid_tick(tick))?;
        drop(advanced);
    }
    Ok(())
}

/// Name of the added work's pass.
pub const ADDED_WORK: &str = "added work";
/// Turns of the shader's loop. Alone on an M3 Max they take about one millisecond.
const ADDED_ROUNDS: u32 = 900;
const ADDED_GROUPS: u32 = 64;
const ADDED_BYTES: u64 = (ADDED_GROUPS * ADDED_GROUPS * 4) as u64;
const ADDED_SHADER: &str = "
override rounds: u32;
@group(0) @binding(0) var<storage, read_write> kept: array<u32>;
@compute @workgroup_size(8, 8)
fn work(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) lane: u32,
) {
    let index = group.x + group.y * 64u;
    var value = f32((index * 64u + lane) % 1021u) * 0.001 + 0.01;
    for (var i = 0u; i < rounds; i += 1u) {
        value = fract(sin(value + f32(i) * 0.015625) * 997.0);
    }
    // Always written, so the loop cannot be left out.
    if value < 2.0 && lane == group.z { kept[index] = bitcast<u32>(value); }
}
";

/// A fixed amount of compute work added to every frame, to prove that a paired timing finds it.
#[derive(Default)]
pub struct AddedWork(Option<(wgpu::ComputePipeline, wgpu::BindGroup)>);

impl AddedWork {
    fn prepare(device: &wgpu::Device) -> (wgpu::ComputePipeline, wgpu::BindGroup) {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(ADDED_WORK),
            source: wgpu::ShaderSource::Wgsl(ADDED_SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(ADDED_WORK),
            layout: None,
            module: &module,
            entry_point: Some("work"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("rounds", f64::from(ADDED_ROUNDS))],
                ..Default::default()
            },
            cache: None,
        });
        let kept = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(ADDED_WORK),
            size: ADDED_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(ADDED_WORK),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: kept.as_entire_binding(),
            }],
        });
        (pipeline, group)
    }

    fn encode(
        (pipeline, group): &(wgpu::ComputePipeline, wgpu::BindGroup),
        pass: &mut wgpu::ComputePass<'_>,
    ) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(ADDED_GROUPS, ADDED_GROUPS, 1);
    }

    /// Time the work by itself, `times` over, one submission at a time, in milliseconds.
    ///
    /// # Errors
    /// A device without timestamps, or a failed readback.
    pub async fn alone(times: usize) -> Result<Vec<f64>, String> {
        let gpu = crate::gpu("added work", Some(wgpu::Backend::Metal)).ok_or("no Metal GPU")?;
        let OpenedDevice { device, queue, .. } = DeviceRecipe::default()
            .open_admitted(&gpu.instance, &gpu.adapter)
            .await
            .map_err(|error| error.to_string())?;
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return Err("the device has no timestamps".to_owned());
        }
        let prepared = Self::prepare(&device);
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some(ADDED_WORK),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolved = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(ADDED_WORK),
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        (0..times)
            .map(|_| {
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(ADDED_WORK),
                    timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                        query_set: &queries,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }),
                });
                Self::encode(&prepared, &mut pass);
                drop(pass);
                encoder.resolve_query_set(&queries, 0..2, &resolved, 0);
                queue.submit([encoder.finish()]);
                let stamps = crate::readback::buffer(&device, &queue, &resolved, ..);
                let stamp = |at: usize| {
                    u64::from_le_bytes(std::array::from_fn(|byte| stamps[at * 8 + byte]))
                };
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a few milliseconds of nanoseconds"
                )]
                let ticks = stamp(1).saturating_sub(stamp(0)) as f64;
                Ok(ticks * f64::from(queue.get_timestamp_period()) / 1.0e6)
            })
            .collect()
    }
}

impl SceneContribution for AddedWork {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses::default()
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.0 = Some(Self::prepare(surface.device));
        Ok(())
    }

    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            resources: vec![(
                ResourceDescriptor::Buffer {
                    bytes: ADDED_BYTES,
                    usage: wgpu::BufferUsages::STORAGE,
                },
                ResourceScope::Persistent {
                    owner: 0,
                    epoch: 0,
                    initialized: true,
                },
            )],
            passes: vec![EffectPass {
                name: ADDED_WORK.into(),
                cadence: EffectCadence::Skippable,
                async_eligible: false,
                accesses: vec![EffectAccess {
                    resource: 0,
                    range: 0..ADDED_BYTES,
                    kind: AccessKind::StorageReadWrite,
                    view: None,
                    history: None,
                }],
            }],
            ..Default::default()
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn encode_effect(&mut self, _: usize, pass: &mut wgpu::ComputePass<'_>, _: &ContributionFrame) {
        if let Some(prepared) = &self.0 {
            Self::encode(prepared, pass);
        }
    }
}
