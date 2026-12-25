//! What an engine program needs to be timed in turns with another build: an offscreen output, one
//! frame drawn and waited for, and a fixed amount of added GPU work to prove the timing with.
//!
//! The messages themselves are `thrum_bench::paired::exchange`; `docs/PAIRED-TIMING.md` joins the two.

use std::{path::PathBuf, time::Duration};

use thrum_render::{
    capabilities::{DeviceRecipe, HardwareLaunchError, OpenedDevice},
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
        EffectCadence, EffectGraph, SceneContribution, SceneSurface,
    },
    present::SurfaceProfile,
    runtime::{
        AdvancedFrame, FrameConfig, FrameError, FrameHost, FrameSample, FrameWorld, SceneSource,
        SurfaceOutput,
    },
    synthetic::RenderScale,
};

/// Longest wait for one frame's completion before the program gives up on it.
const FRAME_DEADLINE: Duration = Duration::from_secs(20);

/// Names a file that each timed frame's picture is written to in turn, as rows of RGBA bytes, so that two
/// versions can be compared at the same frame. The write is outside the frame's time.
const PICTURE: &str = "THRUM_PAIRED_PICTURE";

/// Why a frame could not be drawn and timed.
#[derive(Debug)]
pub enum StageError {
    /// This Mac or build has no Metal GPU.
    NoGpu,
    /// The engine refused the device.
    Device(HardwareLaunchError),
    /// The host refused the frame, or drawing it failed.
    Frame(FrameError),
    /// Waiting for the GPU failed.
    Wait(wgpu::PollError),
    /// The host took the time without drawing the frame.
    NotDrawn(Duration),
    /// The frame did not complete.
    Incomplete(Duration),
    /// The scene's contribution failed.
    Contribution(String),
    /// Another frame was still in flight when this one finished.
    InFlight,
    /// The frame came back without its GPU time.
    Untimed(Duration),
    /// The edits of a timed variant can't be applied to the scene's shaders.
    Edits(String),
    /// No render scale draws at this percentage.
    Scale(u32),
    /// The frame's picture could not be written.
    Picture(std::io::Error),
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoGpu => f.write_str("no Metal GPU with timestamps"),
            Self::Device(error) => write!(f, "Metal device: {error}"),
            Self::Frame(error) => write!(f, "frame: {error}"),
            Self::Wait(error) => write!(f, "waiting for the GPU: {error}"),
            Self::NotDrawn(at) => write!(f, "the frame at {at:?} was not drawn"),
            Self::Incomplete(at) => write!(f, "the frame at {at:?} did not complete"),
            Self::Contribution(error) => write!(f, "scene contribution: {error}"),
            Self::InFlight => f.write_str("another frame is still in flight"),
            Self::Untimed(at) => write!(f, "the frame at {at:?} came back without its GPU time"),
            Self::Edits(error) => write!(f, "shader edits: {error}"),
            Self::Scale(percent) => write!(f, "no render scale draws at {percent}%"),
            Self::Picture(error) => write!(f, "writing the frame's picture: {error}"),
        }
    }
}

impl std::error::Error for StageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Device(error) => Some(error),
            Self::Frame(error) => Some(error),
            Self::Wait(error) => Some(error),
            Self::Picture(error) => Some(error),
            _ => None,
        }
    }
}

/// An offscreen output on the engine's own Metal device.
pub struct Stage {
    /// The opened device, whose recipe follows `THRUM_RECIPE`.
    pub opened: OpenedDevice,
    /// What the output looks like to a host.
    pub profile: SurfaceProfile,
    output: wgpu::Texture,
    view: wgpu::TextureView,
    picture: Option<PathBuf>,
}

impl Stage {
    /// Open the device and an output of `extent` pixels in `format`.
    ///
    /// # Errors
    /// No Metal device, or one the engine refuses.
    pub async fn open(extent: [u32; 2], format: wgpu::TextureFormat) -> Result<Self, StageError> {
        let gpu =
            crate::gpu("paired timing", Some(wgpu::Backend::Metal)).ok_or(StageError::NoGpu)?;
        let opened = DeviceRecipe::default()
            .open_admitted(&gpu.instance, &gpu.adapter)
            .await
            .map_err(StageError::Device)?;
        let picture = std::env::var_os(PICTURE).map(PathBuf::from);
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if picture.is_some() {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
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
            usage,
            view_formats: &[],
        });
        Ok(Self {
            view: output.create_view(&wgpu::TextureViewDescriptor::default()),
            output,
            picture,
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
    ) -> Result<Drawn, StageError> {
        let report = host
            .drive(now, Some(&self.surface()))
            .map_err(StageError::Frame)?;
        if !report.submitted || !report.surface_presented || report.dropped_view {
            return Err(StageError::NotDrawn(now));
        }
        self.opened
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(StageError::Wait)?;
        // The frame is done. Its time takes one more short submission, and a sleeping wait would
        // cost several times what that takes.
        let begun = std::time::Instant::now();
        let sample = loop {
            self.opened
                .device
                .poll(wgpu::PollType::Poll)
                .map_err(StageError::Wait)?;
            if let Some(sample) = host.poll_completed().map_err(StageError::Frame)? {
                break sample;
            }
            if begun.elapsed() > FRAME_DEADLINE {
                return Err(StageError::Incomplete(now));
            }
            // Yielding on a busy Mac gives up a whole time slice, about ten milliseconds.
            std::hint::spin_loop();
        };
        if let Some(error) = host.contribution_error() {
            return Err(StageError::Contribution(error.to_owned()));
        }
        if host.pending_frames() != 0 {
            return Err(StageError::InFlight);
        }
        let gpu_ms = sample
            .gpu_pass_ns
            .as_ref()
            .and_then(thrum_render::timing::SceneGpuTimings::timed_pass_span_nanoseconds)
            .filter(|_| !sample.timing_fault)
            .ok_or(StageError::Untimed(now))?
            / 1.0e6;
        self.write_picture().map_err(StageError::Picture)?;
        Ok(Drawn { sample, gpu_ms })
    }

    fn write_picture(&self) -> std::io::Result<()> {
        let Some(path) = &self.picture else {
            return Ok(());
        };
        let mip = crate::readback::Mip::level(0);
        let (device, queue) = (&self.opened.device, &self.opened.queue);
        let mut texels = crate::readback::texture(device, queue, &self.output, mip, ..);
        let blue_first = wgpu::TextureFormat::Bgra8Unorm;
        if self.profile.format.remove_srgb_suffix() == blue_first {
            for texel in texels.as_chunks_mut::<4>().0 {
                texel.swap(0, 2);
            }
        }
        std::fs::write(path, texels)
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
pub fn scale(percent: u32) -> Result<RenderScale, StageError> {
    RenderScale::STEPS
        .into_iter()
        .find(|scale| scale.percent() == percent)
        .ok_or(StageError::Scale(percent))
}

/// Apply the edits of a timed variant to the shaders made from here on: the text of the file that
/// `scripts/paired_timing.py` writes.
///
/// # Errors
/// A build that applies none, or a file that does not hold pairs.
pub fn try_shader_edits(edits: &str) -> Result<(), StageError> {
    #[cfg(all(
        feature = "live-shaders",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    return thrum_render::live_shaders::try_edits(edits)
        .map_err(|error| StageError::Edits(error.to_string()));
    #[cfg(not(all(
        feature = "live-shaders",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    )))]
    Err(StageError::Edits(format!(
        "this program was built without them ({} bytes given)",
        edits.len()
    )))
}

/// How many shaders each edit of a timed variant changed, for the report. None for a build that
/// times no variants, and for the stock version of one. Ask once the scene has made its shaders and
/// before it draws.
///
/// # Errors
/// A shader that does not compile with the edits, or an edit that no shader of the scene holds,
/// because its time would be the stock version's.
#[cfg_attr(
    not(all(
        feature = "live-shaders",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    )),
    expect(
        clippy::unnecessary_wraps,
        reason = "a build that applies edits can refuse them"
    )
)]
pub fn shader_edits() -> Result<Option<String>, StageError> {
    #[cfg(all(
        feature = "live-shaders",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    {
        let shaders = thrum_render::live_shaders::edited()
            .map_err(|error| StageError::Edits(error.to_string()))?;
        if let Some(unused) = shaders.iter().position(|&shaders| shaders == 0) {
            return Err(StageError::Edits(format!(
                "edit {} finds its text in none of the scene's shaders",
                unused + 1
            )));
        }
        let counts: Vec<String> = shaders.iter().map(ToString::to_string).collect();
        Ok((!counts.is_empty()).then(|| counts.join(", ")))
    }
    #[cfg(not(all(
        feature = "live-shaders",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    )))]
    Ok(None)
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
/// Turns of the shader's loop. Alone on an M3 Max the pass takes about one millisecond.
const ADDED_ROUNDS: u32 = 690;
/// Format of the finished colour before tone mapping.
const FINISHED_COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The work covers a square of this many pixels a side.
const ADDED_SIDE: f32 = 512.0;
/// Output of the pass when it is timed alone, the size `scripts/paired_timing.py` draws at.
const ADDED_OUTPUT: wgpu::Extent3d = wgpu::Extent3d {
    width: 2560,
    height: 1440,
    depth_or_array_layers: 1,
};
const ADDED_SHADER: &str = "
override rounds: u32;
@vertex
fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}
@fragment
fn work(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    var value = f32((u32(at.x) + u32(at.y) * 512u) % 1021u) * 0.001 + 0.01;
    for (var i = 0u; i < rounds; i += 1u) {
        value = fract(sin(value + f32(i) * 0.015625) * 997.0);
    }
    // Added to the picture, so the loop cannot be left out, and too small to change it.
    return vec4(value * 1.0e-12);
}
";

/// Whether this build draws [`AddedWork`]: `THRUM_PAIRED_ADDED_WORK` was set when it was compiled.
pub const ADDS_WORK: bool = option_env!("THRUM_PAIRED_ADDED_WORK").is_some();

/// A fixed amount of GPU work added to every frame, to prove that a paired timing finds it.
///
/// It draws into the finished colour just before tone mapping. The picture waits for it there, so
/// the frame takes longer by the whole of it. Work that nothing waits for, such as a compute pass
/// of its own, runs beside the frame's other passes and need not lengthen the frame at all.
#[derive(Default)]
pub struct AddedWork(Option<wgpu::RenderPipeline>);

impl AddedWork {
    fn prepare(device: &wgpu::Device) -> wgpu::RenderPipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(ADDED_WORK),
            source: wgpu::ShaderSource::Wgsl(ADDED_SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(ADDED_WORK),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let sum = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(ADDED_WORK),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("corner"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("work"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("rounds", f64::from(ADDED_ROUNDS))],
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: FINISHED_COLOUR,
                    blend: Some(wgpu::BlendState {
                        color: sum,
                        alpha: sum,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn draw(pipeline: &wgpu::RenderPipeline, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(pipeline);
        pass.set_viewport(0.0, 0.0, ADDED_SIDE, ADDED_SIDE, 0.0, 1.0);
        pass.draw(0..3, 0..1);
    }

    /// Time the work by itself, `times` over, one submission at a time, in milliseconds.
    ///
    /// # Errors
    /// A device without timestamps, or a failed readback.
    pub async fn alone(times: usize) -> Result<Vec<f64>, StageError> {
        let gpu = crate::gpu("added work", Some(wgpu::Backend::Metal)).ok_or(StageError::NoGpu)?;
        let OpenedDevice { device, queue, .. } = DeviceRecipe::default()
            .open_admitted(&gpu.instance, &gpu.adapter)
            .await
            .map_err(StageError::Device)?;
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return Err(StageError::NoGpu);
        }
        let pipeline = Self::prepare(&device);
        let output = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(ADDED_WORK),
                size: ADDED_OUTPUT,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FINISHED_COLOUR,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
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
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(ADDED_WORK),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &output,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &queries,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                Self::draw(&pipeline, &mut pass);
                drop(pass);
                queue.submit([encoder.finish()]);
                // Metal writes a render pass's stamps when its commands complete, so a resolve
                // recorded with them would read zeros.
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(StageError::Wait)?;
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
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
            after_opaque: vec![AfterOpaquePass {
                name: ADDED_WORK.into(),
                kind: AfterOpaqueKind::PreTone,
                cadence: EffectCadence::EveryFrame,
                accesses: Vec::new(),
                depth: false,
                write_depth: false,
                refraction: false,
                images: AfterOpaqueImages::None,
            }],
            ..Default::default()
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn draw_after_opaque(&self, _: usize, pass: &mut wgpu::RenderPass<'_>, _: &ContributionFrame) {
        if let Some(pipeline) = &self.0 {
            Self::draw(pipeline, pass);
        }
    }
}
