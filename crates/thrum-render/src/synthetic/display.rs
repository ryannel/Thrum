//! Prepared SDR display transform, binding and recording ownership. Camera
//! exposure is resolved separately; output remains relative to display white.

use super::{OUTPUT_FORMAT, RenderError, exposure};
use crate::binding;
use crate::graph::PassBody;
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, GraphColorAttachment, PassScope, PipelineKey,
    ResourceDescriptor, ResourceId, ResourceScope,
};
use crate::pass_key::PassKey;
use crate::shader_constants::{
    DISPLAY_OVERLAY_SHIFT, OVERLAY_EXPOSURE_ZONES, OVERLAY_MOTION, OVERLAY_TEMPORAL_INPUTS,
    OVERLAY_UNDITHERED, TONE_MAP_FILMIC, TONE_MAP_NEUTRAL_HIGHLIGHTS, TONE_MAP_STANDARD,
};
use crate::shaders::wgsl;
use crate::timing::GpuTimings;

pub(crate) mod edr;
pub(crate) mod lens;

pub use lens::{LensPicture, LensShader};

/// Whether the Mac backing-grid diagnostic is requesting exact 8-bit output.
#[cfg(target_os = "macos")]
pub fn mac_backing_grid_requested() -> bool {
    std::env::var("THRUM_MAC_PATTERN").as_deref() == Ok("1")
}

/// Per-view SDR tone/gamut policy, independent of fixed or incident exposure.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum SdrToneMap {
    /// Historical luminance Reinhard followed by maximum-channel normalization.
    #[default]
    Reinhard = 0,
    /// Smooth highlight compression/desaturation without a material shadow toe.
    /// This is not a reproduction of the standard Khronos PBR Neutral operator.
    NeutralHighlights = TONE_MAP_NEUTRAL_HIGHLIGHTS,
    /// Luminance contrast around metered grey, a long shoulder and
    /// constant-luminance gamut compression for high dynamic range scenes.
    Filmic = TONE_MAP_FILMIC,
    /// The response of a new scene: middle grey near sRGB 118 and a sunlit white near 235, with
    /// contrast between them and a shoulder that takes the display's headroom. An SDR capture
    /// and an extended-range panel show one picture up to a stop and a half above grey.
    Standard = TONE_MAP_STANDARD,
}

/// Per-view diagnostic drawn by the display pass in place of the tone-mapped scene.
/// It reads exposed scene luminance before the tone scale, so it is identical for every
/// [`SdrToneMap`], and it writes exact palette codes without dither.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum DisplayOverlay {
    /// The tone-mapped scene. Its pixels are byte-identical to a view with no overlay.
    #[default]
    Off = 0,
    /// Exposed luminance in one-stop false-colour bands, from -6 to +6 stops relative to
    /// an 18% grey Lambertian card lit at the metered illuminance with zero compensation.
    ExposureZones = OVERLAY_EXPOSURE_ZONES,
    /// Motion in render pixels: red is right, green is down, blue is magnitude.
    /// Magenta marks invalid correspondence; olive is stationary.
    Motion = OVERLAY_MOTION,
    /// Actual reactive/depth/motion inputs. Requires temporal inputs at preparation.
    TemporalInputs = OVERLAY_TEMPORAL_INPUTS,
    /// Opaque geometry as seen by camera rays. Select at preparation on a
    /// ray-capable scene to prepare the traced view.
    TracedGeometry = 4,
    /// Ordinary mapped colour without the final 8-bit dither, for exact display comparisons.
    Undithered = OVERLAY_UNDITHERED,
    /// Primary camera rays shaded by radiance at a hit, tone-mapped with the scene.
    TracedReflection = 6,
}

/// Word 7 of the exposure policy and sample: the tone map in bits 0–7 and the
/// overlay in bits 8–15. With the overlay off the word equals the tone-map value.
pub(super) fn display_selectors(tone_map: SdrToneMap, overlay: DisplayOverlay) -> u32 {
    tone_map as u32 | (overlay as u32) << DISPLAY_OVERLAY_SHIFT
}

/// The text of a display pass. `$picture` says how it reads the scene and what film that lands on, and
/// `glow` that the lens's glow is added.
macro_rules! display_text {
    ($picture:expr) => {
        display_text!(@ $picture, wgsl!("synthetic/display/no_glow.wgsl"))
    };
    ($picture:expr, glow) => {
        display_text!(
            @ $picture,
            concat!(
                wgsl!("synthetic/camera_bloom/source.wgsl"),
                "\n",
                wgsl!("synthetic/display/glow.wgsl")
            )
        )
    };
    (@ $picture:expr, $glow:expr) => {
        concat!(
            wgsl!("synthetic/display/srgb.wgsl"),
            "\n",
            wgsl!("synthetic/display/neutral_highlights.wgsl"),
            "\n",
            wgsl!("synthetic/display/filmic.wgsl"),
            "\n",
            wgsl!("synthetic/display/standard.wgsl"),
            "\n",
            wgsl!("synthetic_display.wgsl"),
            "\n",
            $glow,
            "\n",
            $picture
        )
    };
}
use display_text;

pub(crate) const SHADER: &str = display_text!(wgsl!("synthetic/display/plain.wgsl"));
/// The same for a picture with a glow.
pub(crate) const GLOW_SHADER: &str = display_text!(wgsl!("synthetic/display/plain.wgsl"), glow);

/// The uniform record a lens reads.
const LENS_BYTES: u64 = 32;

pub(crate) const DISPLAY_REFERRED_SHADER: &str = concat!(
    wgsl!("synthetic/display/srgb.wgsl"),
    "\n",
    wgsl!("synthetic/display/display_referred.wgsl"),
);

pub(crate) const DISPLAY_REFERRED_PASS: &str = PassKey::DisplayReferred.constant_name();

/// Fixed-exposure display output used when the scene publishes colour only.
#[derive(Clone)]
pub(crate) struct DisplayReferredStage {
    sdr: crate::runtime::RenderPipeline,
    edr: Option<edr::EdrTone>,
}

impl DisplayReferredStage {
    /// The 8-bit transfer, dithered by less than half a code for a lit 2D scene only.
    pub(crate) fn new(device: &crate::runtime::DeviceSite, dither: bool) -> Self {
        let shader = crate::shaders::Shader::DisplayReferred.compile(device, DISPLAY_REFERRED_PASS);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(DISPLAY_REFERRED_PASS),
            entries: &[binding::texture(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            )],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(DISPLAY_REFERRED_PASS),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let sdr = display_pipeline_entry(
            device,
            &shader,
            &pipeline_layout,
            DISPLAY_REFERRED_PASS,
            if dither {
                "dithered_fragment"
            } else {
                "fragment"
            },
        );
        let edr = cfg!(target_os = "macos")
            .then(|| edr::EdrTone::prepare(device, &shader, &layout, "vertex", "float_fragment"));
        Self { sdr, edr }
    }

    pub(crate) fn float(&self) -> Option<&edr::EdrTone> {
        self.edr.as_ref()
    }

    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        colour: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(DISPLAY_REFERRED_PASS),
            layout: &self.sdr.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(colour),
            }],
        })
    }

    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        compiled: &CompiledPass,
        target: GraphColorAttachment<'_>,
        input: &wgpu::BindGroup,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        let mut pass = compiled
            .begin_render(encoder, [Some(target)], None, generation, timings)?
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&self.sdr);
        pass.set_bind_group(0, input, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct SdrToneStage {
    key: PipelineKey,
    /// Whether it adds a glow, which every input then has to hold.
    glow: bool,
    plain: Tone,
    lens: Option<LensTone>,
    prepare_draws: bool,
}

/// One way to turn the scene into a display's colours, for 8 bits and for an extended range.
#[derive(Clone)]
struct Tone {
    pipeline: crate::runtime::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    edr: Option<edr::EdrTone>,
}

/// The same through a lens, prepared beside the plain one so that a scene without a lens, and a
/// lens that shows nothing, pay nothing.
#[derive(Clone)]
struct LensTone {
    tone: Tone,
    filter: wgpu::Sampler,
    values: wgpu::Buffer,
    /// The next picture is drawn through it.
    on: bool,
    bend: f32,
}

/// Graph-bound colour, motion and matching exposure for the retained SDR stage.
/// Colour is pre-exposed scene-linear RGBA16F at `extent`, with the existing
/// source-pixel coordinate convention. Motion remains on the scene render grid. The exposure
/// sample carries its GPU-resolved submitted/sample identity (C07).
#[derive(Clone, Debug)]
pub(crate) struct PreToneInput {
    /// Scene-linear forward composition or a prepared reconstruction output.
    pub colour: ResourceId,
    /// Motion for the diagnostic overlay, in current source pixels.
    pub motion: ResourceId,
    /// Render grid on which the motion vectors were written.
    pub motion_extent: [u32; 2],
    /// Matching resolved exposure sample; never an independently derived gain.
    pub exposure: ResourceId,
    /// What the lens's glow has gathered of the colour, at half its size.
    pub glow: Option<ResourceId>,
    /// Source/output grid for this identity-preserving SDR stage.
    pub extent: [u32; 2],
}

/// Physical views for one admitted pre-tone choice, prepared before readiness.
/// The graph IDs in `PreToneInput` must name these exact resources. Both exposure
/// sides follow the forward/history write side; retained/skipped inputs must
/// retain their matching exposure rather than borrow a newer sample.
#[derive(Clone, Copy)]
pub(crate) struct PreToneViews<'a> {
    /// Colour on the declared source grid.
    pub colour: &'a wgpu::TextureView,
    /// Motion on the scene render grid.
    pub motion: &'a wgpu::TextureView,
    /// Resolved exposure buffers, selected by the submitted frame's write side.
    pub exposure: &'a [wgpu::Buffer; 2],
    /// The glow, for a stage that was prepared with one.
    pub glow: Option<super::camera_bloom::Glow<'a>>,
}

/// Prepared input bindings retain the source resources for their GPU lifetime.
/// Replacing a binding requires a graph compiled with that binding's resources.
pub(crate) struct PreparedPreToneInput {
    plain: ToneInput,
    lens: Option<ToneInput>,
    pub(super) colour: wgpu::TextureView,
    input: PreToneInput,
    generation: u64,
}

/// The bindings of one [`Tone`] for each exposure side, with their recorded draws.
struct ToneInput {
    groups: [wgpu::BindGroup; 2],
    sdr_draws: Option<[wgpu::RenderBundle; 2]>,
    edr_draws: Option<[wgpu::RenderBundle; 2]>,
}

/// Execute-time output of the SDR stage. Surface acquisition remains later.
#[derive(Clone, Copy)]
pub(crate) struct ToneOutput<'a> {
    /// Declared Rgba8Unorm intermediate, retained until presentation/capture.
    pub resource: &'a ResourceId,
    /// Physical view of that intermediate.
    pub view: &'a wgpu::TextureView,
    /// Current submitted forward/history write side (0 or 1).
    pub exposure_side: usize,
}

impl PreToneInput {
    /// The display's read of the glow.
    pub(super) fn glow_read(&self) -> Option<Access> {
        let glow = self.glow.clone()?;
        Some(Access::new(glow, 0..1, AccessKind::SampledRead))
    }
}

impl PreparedPreToneInput {
    /// Declared source identity for this binding; unchanged by surface resize.
    pub(crate) fn input(&self) -> &PreToneInput {
        &self.input
    }

    pub(super) fn check_pass_for(
        pass: &CompiledPass,
        input: &PreToneInput,
    ) -> Result<(), RenderError> {
        let reads = |resource: &ResourceId, kind| {
            let mut reads = pass.reads.iter();
            reads.any(|read| &read.resource == resource && read.kind == kind)
        };
        for (resource, kind) in [
            (&input.colour, AccessKind::SampledRead),
            (&input.motion, AccessKind::SampledRead),
            (&input.exposure, AccessKind::UniformRead),
        ] {
            if !reads(resource, kind) {
                return Err(RenderError::GraphPassMismatch);
            }
        }
        if let Some(glow) = &input.glow
            && !reads(glow, AccessKind::SampledRead)
        {
            return Err(RenderError::GraphPassMismatch);
        }
        Ok(())
    }
}

impl Tone {
    /// `lens` is the text to draw through one. Its bindings follow the plain ones, and those of the glow
    /// follow them.
    fn new(device: &crate::runtime::DeviceSite, lens: Option<&str>, glow: bool) -> Self {
        let mut entries = vec![
            binding::texture(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float {
                    filterable: lens.is_some(),
                },
                wgpu::TextureViewDimension::D2,
            ),
            binding::texture(
                2,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
            binding::uniform(1, wgpu::ShaderStages::FRAGMENT, exposure::SAMPLE_BYTES),
        ];
        if lens.is_some() {
            entries.extend([
                binding::sampler(
                    3,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
                binding::uniform(4, wgpu::ShaderStages::FRAGMENT, LENS_BYTES),
            ]);
        }
        if glow {
            entries.extend(super::camera_bloom::Glow::layout(5));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("synthetic display layout"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("synthetic display"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // A cold, explicit Mac qualification fixture uses this same final output,
        // tap and presentation binding. It changes only the authored diagnostic pixels.
        #[cfg(target_os = "macos")]
        let pattern = mac_backing_grid_requested();
        #[cfg(not(target_os = "macos"))]
        let pattern = false;
        let shader = if let Some(text) = lens {
            crate::shaders::compile_lens(device, "display through a lens", text)
        } else if pattern {
            crate::shaders::Shader::DisplayPattern.compile(device, "synthetic authored SDR display")
        } else if glow {
            crate::shaders::Shader::DisplayGlow.compile(device, "synthetic authored SDR display")
        } else {
            crate::shaders::Shader::Display.compile(device, "synthetic authored SDR display")
        };
        let pipeline = display_pipeline(
            device,
            &shader,
            &pipeline_layout,
            "prepared synthetic tone encode role",
        );
        let edr = (cfg!(target_os = "macos") && !pattern)
            .then(|| edr::EdrTone::prepare(device, &shader, &layout, "edr_vertex", "edr_fragment"));
        Self {
            pipeline,
            layout: layout.into_raw(),
            edr,
        }
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        views: PreToneViews<'_>,
        lens: &[wgpu::BindGroupEntry<'_>],
        record: bool,
    ) -> ToneInput {
        let mut extra = lens.to_vec();
        extra.extend(views.glow.iter().flat_map(|glow| glow.entries(5)));
        let groups = views.exposure.each_ref().map(|exposure| {
            prepare_group(
                device,
                &self.layout,
                views.colour,
                views.motion,
                exposure,
                &extra,
            )
        });
        let sdr_draws = record.then(|| {
            groups.each_ref().map(|group| {
                crate::command_recording::fullscreen_bundle(
                    device,
                    "SDR tone draw",
                    &[Some(OUTPUT_FORMAT)],
                    None,
                    &self.pipeline,
                    &[group],
                )
            })
        });
        let edr_draws = self.edr.as_ref().filter(|_| record).map(|tone| {
            groups
                .each_ref()
                .map(|group| tone.prepare_draw(device, group))
        });
        ToneInput {
            groups,
            sdr_draws,
            edr_draws,
        }
    }
}

impl SdrToneStage {
    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        key: PipelineKey,
        lens: Option<LensShader>,
        glow: bool,
    ) -> Self {
        Self {
            key,
            glow,
            plain: Tone::new(device, None, glow),
            lens: lens.map(|lens| LensTone {
                tone: Tone::new(device, Some(&lens.source(glow)), glow),
                filter: device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("lens"),
                    // Blue is read from a little outside the picture at its edge.
                    address_mode_u: wgpu::AddressMode::MirrorRepeat,
                    address_mode_v: wgpu::AddressMode::MirrorRepeat,
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                }),
                values: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("lens"),
                    size: LENS_BYTES,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
                    mapped_at_creation: false,
                }),
                on: false,
                bend: 0.0,
            }),
            prepare_draws: false,
        }
    }

    /// Say what the lens does to the next picture. A stage without one shows a clean picture.
    pub(super) fn look_through(&mut self, queue: &wgpu::Queue, picture: LensPicture) {
        if let Some(lens) = &mut self.lens {
            lens.on = picture.shows();
            lens.bend = picture.bend;
            if lens.on {
                queue.write_buffer(&lens.values, 0, bytemuck::cast_slice(&picture.words()));
            }
        }
    }

    /// How far the last picture's lens bowed it.
    pub(super) fn bend(&self) -> f32 {
        let lens = self.lens.as_ref().filter(|lens| lens.on);
        lens.map_or(0.0, |lens| lens.bend)
    }

    pub(super) fn write_headroom(&self, queue: &wgpu::Queue, headroom: f32) {
        let tones = std::iter::once(&self.plain).chain(self.lens.as_ref().map(|lens| &lens.tone));
        for edr in tones.filter_map(|tone| tone.edr.as_ref()) {
            edr.write_headroom(queue, headroom);
        }
    }

    /// The tone the next picture is drawn with, and its bindings.
    fn drawn<'a>(&'a self, input: &'a PreparedPreToneInput) -> (&'a Tone, &'a ToneInput) {
        match (&self.lens, &input.lens) {
            (Some(lens), Some(bound)) if lens.on => (&lens.tone, bound),
            _ => (&self.plain, &input.plain),
        }
    }

    pub(super) fn edr<'a>(
        &'a self,
        input: &'a PreparedPreToneInput,
        side: usize,
    ) -> Option<(&'a edr::EdrTone, edr::Input<'a>)> {
        let (tone, bound) = self.drawn(input);
        let draw = bound.edr_draws.as_ref().map(|draws| &draws[side]);
        Some((
            tone.edr.as_ref()?,
            (input.generation, &bound.groups[side], draw),
        ))
    }

    pub(super) fn with_prepared_draws(mut self, enabled: bool) -> Self {
        self.prepare_draws = enabled;
        self
    }

    /// Prepare an admitted input without compiling shaders or changing arithmetic.
    /// # Errors
    /// Refuses incompatible extents, formats, usages or exposure capacity.
    pub(crate) fn prepare_input(
        &self,
        device: &wgpu::Device,
        input: PreToneInput,
        views: PreToneViews<'_>,
    ) -> Result<PreparedPreToneInput, RenderError> {
        for (view, format, extent) in [
            (views.colour, super::SCENE_FORMAT, input.extent),
            (views.motion, super::MOTION_FORMAT, input.motion_extent),
        ] {
            let texture = view.texture();
            if [texture.width(), texture.height()] != extent
                || texture.format() != format
                || texture.sample_count() != 1
                || !texture
                    .usage()
                    .contains(wgpu::TextureUsages::TEXTURE_BINDING)
            {
                return Err(RenderError::TargetExtent);
            }
        }
        if views.exposure.iter().any(|b| {
            b.size() < exposure::SAMPLE_BYTES || !b.usage().contains(wgpu::BufferUsages::UNIFORM)
        }) {
            return Err(RenderError::GraphPassMismatch);
        }
        if input.glow.is_some() != self.glow || views.glow.is_some() != self.glow {
            return Err(RenderError::GraphPassMismatch);
        }
        Ok(PreparedPreToneInput {
            colour: views.colour.clone(),
            plain: self.plain.bind(device, views, &[], self.prepare_draws),
            lens: self.lens.as_ref().map(|lens| {
                let entries = [
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&lens.filter),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: lens.values.as_entire_binding(),
                    },
                ];
                lens.tone.bind(device, views, &entries, self.prepare_draws)
            }),
            input,
            generation: self.key.device_generation,
        })
    }

    /// Declare all tone inputs, including optional motion-overlay reads. A
    /// reconstruction producer writes `input.colour` before this consumer.
    /// # Errors
    /// Refuses foreign IDs or descriptors incompatible with the SDR source grid.
    pub(crate) fn append_graph(
        &self,
        graph: &mut FrameGraph,
        input: &PreToneInput,
        ray_structure: Option<ResourceId>,
        retain_output: bool,
    ) -> Result<(ResourceId, usize), RenderError> {
        let [width, height] = input.extent;
        for (id, format, [width, height]) in [
            (&input.colour, super::SCENE_FORMAT, input.extent),
            (&input.motion, super::MOTION_FORMAT, input.motion_extent),
        ] {
            if !matches!(graph.descriptor(id), Some(ResourceDescriptor::Texture { dimension: crate::graph::TextureKind::D2, width: w, height: h, layers: 1, mips: 1, samples: 1, format: f, usage }) if *w == width && *h == height && *f == format && usage.contains(wgpu::TextureUsages::TEXTURE_BINDING))
            {
                return Err(RenderError::GraphPassMismatch);
            }
        }
        if !matches!(graph.descriptor(&input.exposure), Some(ResourceDescriptor::Buffer { bytes, usage }) if *bytes >= exposure::SAMPLE_BYTES && usage.contains(wgpu::BufferUsages::UNIFORM))
        {
            return Err(RenderError::GraphPassMismatch);
        }
        let output = graph.resource(
            ResourceDescriptor::Texture {
                dimension: crate::graph::TextureKind::D2,
                width,
                height,
                layers: 1,
                mips: 1,
                samples: 1,
                format: OUTPUT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::TEXTURE_BINDING,
            },
            ResourceScope::Transient,
        )?;
        let pass = graph.declare(
            PassKey::Display,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(self.key),
                accesses: [
                    Access::new(input.motion.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(input.colour.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(
                        input.exposure.clone(),
                        0..exposure::SAMPLE_BYTES,
                        AccessKind::UniformRead,
                    ),
                    Access::new(output.clone(), 0..1, AccessKind::AttachmentClear),
                ]
                .into_iter()
                .chain(input.glow_read())
                .chain(
                    ray_structure.map(|resource| Access::new(resource, 0..1, AccessKind::RayQuery)),
                )
                .collect(),
                external_side_effect: retain_output,
            },
        );
        Ok((output, pass))
    }

    /// Encode the retained SDR shader against one prepared graph-bound input.
    /// # Errors
    /// Refuses stale generations, wrong exposure sides or mismatched graph reads.
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        input: &PreparedPreToneInput,
        compiled: &CompiledPass,
        output: ToneOutput<'_>,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        self.encode_for(
            encoder,
            generation,
            input,
            &input.input,
            compiled,
            output,
            timings,
        )
    }

    pub(crate) fn encode_for(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        input: &PreparedPreToneInput,
        expected: &PreToneInput,
        compiled: &CompiledPass,
        output: ToneOutput<'_>,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        if generation != input.generation
            || generation != self.key.device_generation
            || output.exposure_side > 1
        {
            return Err(RenderError::StaleTarget);
        }
        if compiled.pipeline != Some(self.key) {
            return Err(RenderError::GraphPassMismatch);
        }
        PreparedPreToneInput::check_pass_for(compiled, expected)?;
        if [
            output.view.texture().width(),
            output.view.texture().height(),
        ] != input.input().extent
        {
            return Err(RenderError::TargetExtent);
        }
        let mut pass = compiled
            .begin_render(
                encoder,
                [Some(GraphColorAttachment {
                    resource: output.resource,
                    range: 0..1,
                    view: output.view,
                    clear: wgpu::Color::BLACK,
                })],
                None,
                generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let side = output.exposure_side;
        let (tone, bound) = self.drawn(input);
        crate::command_recording::draw_fullscreen(
            &mut pass,
            &tone.pipeline,
            &[&bound.groups[side]],
            bound.sdr_draws.as_ref().map(|draws| &draws[side]),
        );
        Ok(())
    }
}

fn display_pipeline(
    device: &crate::runtime::DeviceSite,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    label: &str,
) -> crate::runtime::RenderPipeline {
    display_pipeline_entry(device, shader, layout, label, "fragment")
}

fn display_pipeline_entry(
    device: &crate::runtime::DeviceSite,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    label: &str,
    entry: &str,
) -> crate::runtime::RenderPipeline {
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OUTPUT_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn prepare_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    scene: &wgpu::TextureView,
    motion: &wgpu::TextureView,
    exposure: &wgpu::Buffer,
    lens: &[wgpu::BindGroupEntry<'_>],
) -> wgpu::BindGroup {
    let mut entries = vec![
        wgpu::BindGroupEntry {
            binding: 2,
            resource: wgpu::BindingResource::TextureView(motion),
        },
        wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(scene),
        },
        wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: exposure,
                offset: 0,
                size: wgpu::BufferSize::new(exposure::SAMPLE_BYTES),
            }),
        },
    ];
    entries.extend_from_slice(lens);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("synthetic display inputs"),
        layout,
        entries: &entries,
    })
}

#[cfg(test)]
mod tests;
