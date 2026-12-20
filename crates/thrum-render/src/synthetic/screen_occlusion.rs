//! Screen-space visibility from the submitted opaque depth and motion targets.
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use super::{
    OffscreenTarget, PreparedSynthetic, SceneContext, SyntheticTargetInputs, SyntheticView,
    raytrace::soft::{descriptor, history_views, sampled, view_entry, write},
};
use crate::{
    binding,
    contribution::{QualityInvalidation, QualityKnob, QualitySettings},
    error::RenderError,
    graph::{
        Access, AccessKind, CompiledPass, FrameGraph, PassBody, PassScope, PipelineKey,
        ResourceDescriptor, ResourceId, ResourceScope,
    },
    pass_key::{PassKey, PipelineRole},
    records::AmbientFrame,
    runtime::DeviceSite,
    shaders::Shader,
};

const TILE: u32 = 8;
const FRAME_BYTES: u64 = size_of::<AmbientFrame>() as u64;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const VISIBILITY: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
const GEOMETRY: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const BOUNCE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const COMPUTE: wgpu::ShaderStages = wgpu::ShaderStages::COMPUTE;
const FLOAT: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };

pub(super) const QUALITY: &str = "Screen-space occlusion gather quality";
pub(crate) const SETTLE: u32 = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub(crate) enum Stage {
    Depth,
    Mip(u32),
    Gather,
    Resolve,
    /// LIGHTING's bounce filter, after the gather that wrote it.
    BounceResolve,
}

impl Stage {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Depth => "screen-space occlusion depth",
            Self::Mip(1) => "screen-space occlusion depth mip 1",
            Self::Mip(_) => "screen-space occlusion depth mip 2",
            Self::Gather => "screen-space occlusion gather",
            Self::Resolve => "screen-space occlusion resolve",
            Self::BounceResolve => "screen-space bounce resolve",
        }
    }

    pub(crate) const fn slot(self) -> u32 {
        match self {
            Self::Depth => 0,
            Self::Mip(_) => 1,
            Self::Gather => 2,
            Self::Resolve => 3,
            Self::BounceResolve => 4,
        }
    }
}

/// The occlusion gather with LIGHTING's bounce composed in. The occlusion
/// text is unchanged for a scene that does not select the bounce.
pub(crate) fn screen_bounce_source() -> String {
    const SHARE: &str = "slice_occlusion += falloff * cosine * f32(countOneBits(mask & ~covered));";
    const STORE: &str = "textureStore(gathered, texel, vec4(";
    let mut source = Shader::ScreenOcclusion.source().into_owned();
    assert_eq!(source.matches(SHARE).count(), 1, "one blocking share");
    assert_eq!(source.matches(STORE).count(), 3, "three gather stores");
    source = source.replace(
        SHARE,
        &format!(
            "bounce_add(sample.zw, centre_delta, falloff, cosine, mask & ~covered);\n                {SHARE}"
        ),
    );
    source = source.replace(STORE, "bounce_store(texel, vec4(");
    source.push_str(crate::shaders::wgsl!("synthetic/screen_bounce.wgsl"));
    source
}

pub(super) fn settings() -> QualitySettings {
    QualitySettings::new(vec![QualityKnob {
        name: QUALITY.into(),
        effect: "Screen-space occlusion horizon slices and steps",
        value: 2,
        range: 0..=2,
        invalidation: QualityInvalidation::None,
        governor_steps: Some([2, 1, 0]),
    }])
    .expect("valid screen-space occlusion quality")
}

#[derive(Clone)]
pub(super) struct Pipelines {
    stages: [wgpu::ComputePipeline; 4],
    layouts: [crate::runtime::PipelineInput<wgpu::BindGroupLayout>; 4],
    /// LIGHTING's bounce resolve, present only when the scene selects the bounce.
    bounce: Option<(
        wgpu::ComputePipeline,
        crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    )>,
    /// Whether the occlusion value is the scene's ambient occlusion. A pass
    /// prepared for the bounce alone leaves the light step's contact at one.
    contact: bool,
}

pub(super) struct ScreenOcclusion {
    pub(super) pipelines: Pipelines,
    pub(super) settings: QualitySettings,
    radius: f32,
    submitted: Option<Sample>,
    pending: Option<Sample>,
}

/// What the gather serves: the scene's occlusion, LIGHTING's bounce, or both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Outputs {
    pub(super) contact: bool,
    pub(super) bounce: bool,
}

struct Sample {
    identity: Arc<()>,
    drawn: [u32; 2],
    phase: u32,
}

#[derive(Clone)]
struct History {
    identity: Arc<()>,
    values: [wgpu::TextureView; 2],
}

pub(super) struct Resources {
    depth: ResourceId,
    geometry: ResourceId,
    mips: u32,
    bounce: Option<BounceResources>,
}

struct BounceResources {
    gathered: ResourceId,
    history: [ResourceId; 2],
}

type LightGroups = [[wgpu::BindGroup; 2]; 2];

pub(super) struct Target {
    history: History,
    frame: wgpu::Buffer,
    depth: wgpu::BindGroup,
    mips: Vec<wgpu::BindGroup>,
    /// One gather group, or one for each exposure side with the bounce.
    gather: Vec<wgpu::BindGroup>,
    geometry: wgpu::TextureView,
    resolve: [wgpu::BindGroup; 2],
    bounce: Option<BounceTarget>,
    contact: bool,
    lights: Mutex<Option<(Option<wgpu::Tlas>, LightGroups)>>,
}

struct BounceTarget {
    gathered: wgpu::TextureView,
    history: History,
    resolve: [wgpu::BindGroup; 2],
}

impl Pipelines {
    pub(super) fn outputs(&self) -> Outputs {
        Outputs {
            contact: self.contact,
            bounce: self.bounce.is_some(),
        }
    }
}

impl ScreenOcclusion {
    pub(super) fn new(device: &DeviceSite, radius: f32, outputs: Outputs) -> Self {
        let uniform = binding::uniform(0, COMPUTE, FRAME_BYTES);
        let mut entries = [
            vec![
                uniform,
                sampled(1, COMPUTE, wgpu::TextureSampleType::Depth),
                write(3, DEPTH),
            ],
            vec![sampled(2, COMPUTE, FLOAT), write(3, DEPTH)],
            vec![
                uniform,
                sampled(1, COMPUTE, wgpu::TextureSampleType::Depth),
                sampled(2, COMPUTE, FLOAT),
                write(5, GEOMETRY),
            ],
            vec![
                uniform,
                sampled(4, COMPUTE, FLOAT),
                sampled(6, COMPUTE, FLOAT),
                sampled(7, COMPUTE, FLOAT),
                write(8, VISIBILITY),
            ],
        ];
        if outputs.bounce {
            entries[2].extend([
                sampled(9, COMPUTE, FLOAT),
                binding::uniform(10, COMPUTE, size_of::<[f32; 4]>() as u64),
                write(11, BOUNCE),
            ]);
        }
        // The occlusion's own stages keep their module. Only the gather, which
        // makes both outputs, and the bounce's resolve come from the composed one.
        let shader = Shader::ScreenOcclusion.compile(device, "screen-space occlusion");
        let bounce_shader = outputs
            .bounce
            .then(|| Shader::ScreenBounce.compile(device, "screen-space occlusion and bounce"));
        let stages = [Stage::Depth, Stage::Mip(1), Stage::Gather, Stage::Resolve];
        let layouts = std::array::from_fn(|index| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(stages[index].name()),
                entries: &entries[index],
            })
        });
        let pipelines = std::array::from_fn(|index| {
            let label = Some(stages[index].name());
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label,
                bind_group_layouts: &[Some(&layouts[index])],
                immediate_size: 0,
            });
            device.compute(&wgpu::ComputePipelineDescriptor {
                label,
                layout: Some(&layout),
                module: if index == 2 {
                    bounce_shader.as_ref().unwrap_or(&shader)
                } else {
                    &shader
                },
                entry_point: Some(["reduce_depth", "depth_mip", "gather", "resolve"][index]),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        });
        let bounce = outputs.bounce.then(|| {
            let stage = Stage::BounceResolve;
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(stage.name()),
                entries: &[
                    uniform,
                    sampled(4, COMPUTE, FLOAT),
                    sampled(6, COMPUTE, FLOAT),
                    sampled(12, COMPUTE, FLOAT),
                    write(13, BOUNCE),
                    sampled(14, COMPUTE, FLOAT),
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(stage.name()),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(stage.name()),
                layout: Some(&pipeline_layout),
                module: bounce_shader.as_ref().expect("bounce module"),
                entry_point: Some("resolve_bounce"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            (pipeline, layout)
        });
        Self {
            pipelines: Pipelines {
                stages: pipelines,
                layouts,
                bounce,
                contact: outputs.contact,
            },
            settings: settings(),
            radius,
            submitted: None,
            pending: None,
        }
    }

    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        target: &Target,
        (view, previous): (&SyntheticView, &SyntheticView),
        drawn: [u32; 2],
        transform_valid: bool,
    ) {
        let old = self
            .submitted
            .as_ref()
            .filter(|old| transform_valid && Arc::ptr_eq(&old.identity, &target.history.identity));
        let phase = old.map_or(0, |sample| sample.phase.wrapping_add(1));
        let jitter = |view: &SyntheticView| {
            if view.raster_jitter_enabled() {
                view.raster_jitter_pixels()
            } else {
                [0.0; 2]
            }
        };
        let camera = glam::Vec3::from_array(view.camera_position());
        let inverse = (view.raster_projection() * glam::Mat4::from_translation(camera)).inverse();
        let frame = AmbientFrame {
            inverse: inverse.to_cols_array_2d(),
            previous: previous.view_proj_columns(),
            camera: camera.extend(0.0).to_array(),
            extent: drawn,
            jitter_delta: jitter(previous),
            stride: 2,
            valid: u32::from(old.is_some()),
            phase,
            settle: SETTLE,
            radius: self.radius,
            quality: self.settings.knobs()[0].value,
            padding: [0; 2],
            written_extent: old.map_or(drawn, |old| old.drawn),
            current_jitter: jitter(view),
        };
        queue.write_buffer(&target.frame, 0, bytemuck::bytes_of(&frame));
        self.pending = Some(Sample {
            identity: Arc::clone(&target.history.identity),
            drawn,
            phase,
        });
    }

    pub(super) fn submitted(&mut self) {
        self.submitted = self.pending.take();
    }
}

impl Resources {
    pub(super) fn declare(
        graph: &mut FrameGraph,
        key: PipelineKey,
        extent: [u32; 2],
        forward: &mut Vec<Access>,
        outputs: Outputs,
    ) -> Result<(Self, Access, [ResourceId; 2]), RenderError> {
        let extent = extent.map(|axis| axis.div_ceil(2));
        let mips = extent[0].min(extent[1]).ilog2().min(2) + 1;
        let mut depth_descriptor = descriptor(extent, DEPTH);
        if let ResourceDescriptor::Texture { mips: count, .. } = &mut depth_descriptor {
            *count = mips;
        }
        let depth = graph.resource(depth_descriptor, ResourceScope::Transient)?;
        let geometry = graph.resource(descriptor(extent, GEOMETRY), ResourceScope::Transient)?;
        let uniform = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: FRAME_BYTES,
                usage: wgpu::BufferUsages::UNIFORM,
            },
            ResourceScope::Imported { initialized: true },
        )?;
        let params = Access::new(uniform, 0..FRAME_BYTES, AccessKind::UniformRead);
        let visibility = |graph: &mut FrameGraph| {
            graph.resource(
                descriptor(extent, VISIBILITY),
                ResourceScope::History {
                    owner: 0x4143,
                    epoch: key.device_generation,
                    initialized: true,
                },
            )
        };
        let history = [visibility(graph)?, visibility(graph)?];
        forward.extend([
            params.clone(),
            Access::new(history[0].clone(), 0..1, AccessKind::SampledRead),
        ]);
        let bounce = if outputs.bounce {
            let gathered = graph.resource(descriptor(extent, BOUNCE), ResourceScope::Transient)?;
            let light = |graph: &mut FrameGraph| {
                graph.resource(
                    descriptor(extent, BOUNCE),
                    ResourceScope::History {
                        owner: 0x4c49,
                        epoch: key.device_generation,
                        initialized: true,
                    },
                )
            };
            let history = [light(graph)?, light(graph)?];
            forward.push(Access::new(
                history[0].clone(),
                0..1,
                AccessKind::SampledRead,
            ));
            Some(BounceResources { gathered, history })
        } else {
            None
        };
        Ok((
            Self {
                depth,
                geometry,
                mips,
                bounce,
            },
            params,
            history,
        ))
    }

    pub(super) fn append(
        &self,
        graph: &mut FrameGraph,
        keys: &mut BTreeSet<PipelineKey>,
        base: PipelineKey,
        inputs: (usize, &ResourceId, &ResourceId, Access, [ResourceId; 2]),
        scene: &ResourceId,
    ) -> Result<usize, RenderError> {
        let (forward, depth, motion, params, history) = inputs;
        let read = |id: &ResourceId, range| Access::new(id.clone(), range, AccessKind::SampledRead);
        let write =
            |id: &ResourceId, range| Access::new(id.clone(), range, AccessKind::StorageWrite);
        let mut declare = |stage: Stage, accesses| {
            let key = PipelineRole::ScreenOcclusion(stage.slot()).key(base);
            keys.insert(key);
            graph.declare(
                PassKey::ScreenOcclusion(stage),
                PassBody {
                    scope: PassScope::View(1),
                    pipeline: Some(key),
                    accesses,
                    external_side_effect: true,
                },
            )
        };
        let reduce = declare(
            Stage::Depth,
            vec![params.clone(), read(depth, 0..1), write(&self.depth, 0..1)],
        );
        for mip in 1..self.mips {
            let level = u64::from(mip);
            declare(
                Stage::Mip(mip),
                vec![
                    read(&self.depth, level - 1..level),
                    write(&self.depth, level..level + 1),
                ],
            );
        }
        let mut gather_accesses = vec![
            params.clone(),
            read(depth, 0..1),
            read(&self.depth, 0..u64::from(self.mips)),
            write(&self.geometry, 0..1),
        ];
        if let Some(bounce) = &self.bounce {
            gather_accesses.extend([read(scene, 0..1), write(&bounce.gathered, 0..1)]);
        }
        let gather = declare(Stage::Gather, gather_accesses);
        let resolve = declare(
            Stage::Resolve,
            vec![
                params.clone(),
                read(&self.geometry, 0..1),
                read(motion, 0..1),
                read(&history[0], 0..1),
                write(&history[1], 0..1),
            ],
        );
        let bounce_resolve = self.bounce.as_ref().map(|bounce| {
            declare(
                Stage::BounceResolve,
                vec![
                    params,
                    read(&self.geometry, 0..1),
                    read(motion, 0..1),
                    read(&bounce.gathered, 0..1),
                    read(&bounce.history[0], 0..1),
                    write(&bounce.history[1], 0..1),
                ],
            )
        });
        graph.select_producer(forward, reduce, depth)?;
        graph.select_producer(forward, gather, depth)?;
        graph.select_producer(forward, resolve, motion)?;
        let Some(bounce_resolve) = bounce_resolve else {
            return Ok(resolve);
        };
        graph.select_producer(forward, gather, scene)?;
        graph.select_producer(forward, bounce_resolve, motion)?;
        graph.dependency(resolve, bounce_resolve)?;
        Ok(bounce_resolve)
    }
}

impl Target {
    pub(super) fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        extent: [u32; 2],
        source: [&wgpu::TextureView; 2],
        depth: &wgpu::Texture,
        geometry: wgpu::TextureView,
        bounce: Option<BounceSource<'_>>,
    ) -> Self {
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screen-space occlusion frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let all_depth = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let mip_count = depth.mip_level_count();
        let views: Vec<_> = (0..mip_count)
            .map(|level| {
                depth.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let bind = |stage: Stage, entries: &[wgpu::BindGroupEntry<'_>]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(stage.name()),
                layout: &pipelines.layouts[stage.slot() as usize],
                entries,
            })
        };
        let uniform = wgpu::BindGroupEntry {
            binding: 0,
            resource: frame.as_entire_binding(),
        };
        let depth = bind(
            Stage::Depth,
            &[
                uniform.clone(),
                view_entry(1, source[0]),
                view_entry(3, &views[0]),
            ],
        );
        let mips = views
            .windows(2)
            .enumerate()
            .map(|(i, levels)| {
                // The input view has one level, rebased to level zero.
                bind(
                    Stage::Mip(u32::try_from(i + 1).expect("short depth mip chain")),
                    &[view_entry(2, &levels[0]), view_entry(3, &levels[1])],
                )
            })
            .collect();
        let gather_entries = [
            uniform,
            view_entry(1, source[0]),
            view_entry(2, &all_depth),
            view_entry(5, &geometry),
        ];
        let half = extent.map(|axis| axis.div_ceil(2));
        let history = History {
            identity: Arc::new(()),
            values: history_views(device, "screen-space occlusion history", half, VISIBILITY),
        };
        let resolve =
            Self::resolve_groups(device, pipelines, &frame, &geometry, source[1], &history);
        let (gather, bounce) = match bounce {
            Some(BounceSource {
                scene,
                exposure,
                gathered,
            }) => {
                let gather = exposure
                    .iter()
                    .map(|exposure| {
                        let mut entries = gather_entries.to_vec();
                        entries.extend([
                            view_entry(9, scene),
                            wgpu::BindGroupEntry {
                                binding: 10,
                                resource: exposure.as_entire_binding(),
                            },
                            view_entry(11, &gathered),
                        ]);
                        bind(Stage::Gather, &entries)
                    })
                    .collect();
                let history = History {
                    identity: Arc::new(()),
                    values: history_views(device, "screen-space bounce history", half, BOUNCE),
                };
                let resolve = BounceTarget::resolve_groups(
                    device, pipelines, &frame, &geometry, source[1], &gathered, &history,
                );
                (
                    gather,
                    Some(BounceTarget {
                        gathered,
                        history,
                        resolve,
                    }),
                )
            }
            None => (vec![bind(Stage::Gather, &gather_entries)], None),
        };
        Self {
            history,
            frame,
            depth,
            mips,
            gather,
            geometry,
            resolve,
            bounce,
            contact: pipelines.contact,
            lights: Mutex::new(None),
        }
    }

    /// The bounce's frame and history side for the light step. The frame is
    /// bound only where the occlusion's own frame binding is absent.
    pub(super) fn bounce_inputs(&self, side: usize) -> Option<BounceInputs<'_>> {
        self.bounce.as_ref().map(|bounce| {
            (
                (!self.contact).then_some(&self.frame),
                &bounce.history.values[side],
            )
        })
    }

    /// Whether this pass supplies the scene's ambient occlusion.
    pub(super) fn contact(&self) -> bool {
        self.contact
    }

    fn resolve_groups(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        frame: &wgpu::Buffer,
        geometry: &wgpu::TextureView,
        motion: &wgpu::TextureView,
        history: &History,
    ) -> [wgpu::BindGroup; 2] {
        std::array::from_fn(|read| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(Stage::Resolve.name()),
                layout: &pipelines.layouts[Stage::Resolve.slot() as usize],
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: frame.as_entire_binding(),
                    },
                    view_entry(4, geometry),
                    view_entry(6, motion),
                    view_entry(7, &history.values[read]),
                    view_entry(8, &history.values[1 - read]),
                ],
            })
        })
    }

    pub(super) fn light_group(
        &self,
        scene: &PreparedSynthetic,
        tlas: Option<&wgpu::Tlas>,
        soft: Option<&super::raytrace::soft::SoftTarget>,
        opacity_side: usize,
    ) -> Result<wgpu::BindGroup, RenderError> {
        let mut cache = self
            .lights
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?;
        if cache.as_ref().is_none_or(|(old, _)| old.as_ref() != tlas) {
            *cache = Some((
                tlas.cloned(),
                std::array::from_fn(|side| {
                    scene.create_ambient_light_groups(
                        tlas,
                        soft.map(|soft| (soft, side)),
                        self.contact
                            .then(|| (&self.frame, &self.history.values[side])),
                        self.bounce_inputs(side),
                    )
                }),
            ));
        }
        Ok(cache
            .as_ref()
            .expect("screen-space occlusion light groups")
            .1[1 - scene.history.write_side()][opacity_side]
            .clone())
    }
}

/// The bounce's frame, where the light step has no occlusion frame of this
/// pass, and the history it reads.
pub(super) type BounceInputs<'a> = (Option<&'a wgpu::Buffer>, &'a wgpu::TextureView);

pub(super) struct BounceSource<'a> {
    scene: &'a wgpu::TextureView,
    exposure: &'a [wgpu::Buffer; 2],
    gathered: wgpu::TextureView,
}

impl BounceTarget {
    fn resolve_groups(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        frame: &wgpu::Buffer,
        geometry: &wgpu::TextureView,
        motion: &wgpu::TextureView,
        gathered: &wgpu::TextureView,
        history: &History,
    ) -> [wgpu::BindGroup; 2] {
        let layout = &pipelines.bounce.as_ref().expect("bounce pipelines").1;
        std::array::from_fn(|read| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(Stage::BounceResolve.name()),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: frame.as_entire_binding(),
                    },
                    view_entry(4, geometry),
                    view_entry(6, motion),
                    view_entry(12, &history.values[read]),
                    view_entry(13, &history.values[1 - read]),
                    view_entry(14, gathered),
                ],
            })
        })
    }
}

/// The light step's bindings for the bounce (LIGHTING).
pub(super) fn bounce_light_entries(frame: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = vec![sampled(
        crate::light_group::BOUNCE_HISTORY,
        wgpu::ShaderStages::FRAGMENT,
        FLOAT,
    )];
    if frame {
        entries.push(binding::uniform(
            crate::light_group::BOUNCE_FRAME,
            wgpu::ShaderStages::FRAGMENT,
            FRAME_BYTES,
        ));
    }
    entries
}

pub(super) fn bounce_light_bindings(
    (frame, history): BounceInputs<'_>,
) -> Vec<wgpu::BindGroupEntry<'_>> {
    let mut entries = vec![view_entry(crate::light_group::BOUNCE_HISTORY, history)];
    if let Some(frame) = frame {
        entries.push(wgpu::BindGroupEntry {
            binding: crate::light_group::BOUNCE_FRAME,
            resource: frame.as_entire_binding(),
        });
    }
    entries
}

impl SyntheticTargetInputs {
    pub(super) fn prepare_screen_occlusion(
        &self,
        device: &wgpu::Device,
        textures: &crate::graph::GraphTextures,
        resources: Option<&Resources>,
        source: [&wgpu::TextureView; 2],
        scene: &wgpu::TextureView,
        extent: [u32; 2],
    ) -> Result<Option<Target>, RenderError> {
        self.screen_occlusion
            .as_ref()
            .zip(resources)
            .map(|(pipelines, ids)| {
                let depth = textures
                    .texture(&ids.depth)
                    .ok_or(RenderError::GraphPassMismatch)?;
                let geometry = textures
                    .texture(&ids.geometry)
                    .ok_or(RenderError::GraphPassMismatch)?;
                let bounce = ids
                    .bounce
                    .as_ref()
                    .map(|bounce| {
                        textures
                            .texture(&bounce.gathered)
                            .ok_or(RenderError::GraphPassMismatch)
                            .map(|gathered| BounceSource {
                                scene,
                                exposure: &self.exposure_samples,
                                gathered: gathered
                                    .create_view(&wgpu::TextureViewDescriptor::default()),
                            })
                    })
                    .transpose()?;
                Ok(Target::new(
                    device,
                    pipelines,
                    extent,
                    source,
                    depth,
                    geometry.create_view(&wgpu::TextureViewDescriptor::default()),
                    bounce,
                ))
            })
            .transpose()
    }
}

impl OffscreenTarget {
    pub(super) fn share_screen_occlusion_history(
        &mut self,
        inputs: &SyntheticTargetInputs,
        first: &Self,
    ) {
        if let Some(((target, first), pipelines)) = self
            .screen_occlusion
            .as_mut()
            .zip(first.screen_occlusion.as_ref())
            .zip(inputs.screen_occlusion.as_ref())
        {
            target.history.clone_from(&first.history);
            target.resolve = Target::resolve_groups(
                &self.device,
                pipelines,
                &target.frame,
                &target.geometry,
                &self.motion_view,
                &target.history,
            );
            if let Some((bounce, first)) = target.bounce.as_mut().zip(first.bounce.as_ref()) {
                bounce.history.clone_from(&first.history);
                bounce.resolve = BounceTarget::resolve_groups(
                    &self.device,
                    pipelines,
                    &target.frame,
                    &target.geometry,
                    &self.motion_view,
                    &bounce.gathered,
                    &bounce.history,
                );
            }
            // Light groups bind the history views; rebuild them for the shared pair.
            if let Ok(mut lights) = target.lights.lock() {
                *lights = None;
            }
        }
    }
}

#[cfg(test)]
impl Target {
    /// The occlusion and bounce history sides the next light step reads.
    pub(super) fn latest(
        &self,
        scene: &PreparedSynthetic,
    ) -> (&wgpu::Texture, Option<&wgpu::Texture>) {
        let side = 1 - scene.history.write_side();
        (
            self.history.values[side].texture(),
            self.bounce
                .as_ref()
                .map(|bounce| bounce.history.values[side].texture()),
        )
    }
}

impl PreparedSynthetic {
    /// Requested and prepared global illumination, with any fallback reason (LIGHTING).
    pub fn global_illumination_selection(
        &self,
    ) -> crate::capabilities::GlobalIlluminationSelection {
        self.global_illumination
    }
}

impl SceneContext<'_> {
    pub(super) fn screen_occlusion(
        &mut self,
        stage: Stage,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let (prepared, target) = self
            .prepared
            .screen_occlusion
            .as_ref()
            .zip(self.target.screen_occlusion.as_ref())
            .ok_or(RenderError::GraphPassMismatch)?;
        let mut pass = compiled
            .begin_compute(self.encoder, self.generation, self.timings.as_deref_mut())?
            .ok_or(RenderError::GraphPassMismatch)?;
        let read = 1 - self.prepared.history.write_side();
        let mut extent = self.target.drawn.map(|axis| axis.div_ceil(2));
        let (pipeline, group) = match stage {
            Stage::Depth => (&prepared.pipelines.stages[0], &target.depth),
            Stage::Mip(level) => {
                extent = extent.map(|axis| (axis >> level).max(1));
                (
                    &prepared.pipelines.stages[1],
                    &target.mips[level as usize - 1],
                )
            }
            Stage::Gather => (
                &prepared.pipelines.stages[2],
                &target.gather[self.exposure_side.min(target.gather.len() - 1)],
            ),
            Stage::Resolve => (&prepared.pipelines.stages[3], &target.resolve[read]),
            Stage::BounceResolve => (
                &prepared
                    .pipelines
                    .bounce
                    .as_ref()
                    .ok_or(RenderError::GraphPassMismatch)?
                    .0,
                &target
                    .bounce
                    .as_ref()
                    .ok_or(RenderError::GraphPassMismatch)?
                    .resolve[read],
            ),
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(extent[0].div_ceil(TILE), extent[1].div_ceil(TILE), 1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_occlusion_selection_quality_declares_all_tiers_and_keeps_history() {
        let mut settings = settings();
        let knob = &settings.knobs()[0];
        assert_eq!(knob.governor_steps, Some([2, 1, 0]));
        assert_eq!(knob.invalidation, QualityInvalidation::None);
        settings.set(QUALITY, 0).unwrap();
        assert_eq!(settings.commit(), QualityInvalidation::None);
        assert_eq!(settings.knobs()[0].value, 0);
    }
}
