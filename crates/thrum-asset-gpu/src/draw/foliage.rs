//! Portable indexed instancing for rooted plants. Static streams are written once per publication;
//! each recording stages one small wind sample per material batch.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use thrum_render::{
    binding,
    contribution::{
        ContributionFrame, EffectTime, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
        ShadowBounds,
    },
};
use wgpu::util::DeviceExt;

use super::{Pipelines as CookedPipelines, caster_depth, cooked_vertex_source};
use crate::{MeshPlacement, load::GpuMesh};

mod coverage;

const WIND: &str = include_str!("foliage/wind.wgsl");
const FORWARD: &str = include_str!("foliage/forward.wgsl");
const SHADOW: &str = include_str!("foliage/shadow.wgsl");
const ALPHA_CUTOFF: f64 = 0.5;
const STRIDE: u64 = size_of::<Instance>() as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    phase: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sample {
    current: [f32; 4],
    previous: [f32; 4],
}

#[derive(Clone, Copy)]
struct History {
    clock: EffectTime,
    value: [f32; 3],
}

impl History {
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded wind clock does not store unbounded time"
    )]
    fn new(frame: &ContributionFrame, wind: [f32; 2]) -> Self {
        let clock = frame.time;
        // Wave rates in WGSL are rational multiples of 0.01 radians/sec. Only wrap at a
        // common period for all three waves (including 2.8 * 1.65 = 4.62).
        let period = std::f64::consts::TAU * 100.0;
        let ticks = clock.tick.saturating_sub(1) as f64 + f64::from(clock.alpha);
        let seconds = (ticks * clock.tick_duration.as_secs_f64()).rem_euclid(period);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "wrap bounds the encoded seconds"
        )]
        let seconds = seconds as f32;
        Self {
            clock,
            value: [wind[0], wind[1], seconds],
        }
    }

    fn same_timeline(self, other: Self) -> bool {
        self.clock.epoch == other.clock.epoch && self.clock.timeline == other.clock.timeline
    }
}

pub(super) struct Pipelines {
    coverage: Option<coverage::Probe>,
    pub(super) sun_draws: std::cell::Cell<usize>,
    forward: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    shadow: Option<[wgpu::RenderPipeline; 2]>,
    forward_group: wgpu::BindGroupLayout,
    shadow_group: wgpu::BindGroupLayout,
}

pub(super) struct Batch {
    coverage: Option<wgpu::BindGroup>,
    forward: wgpu::BindGroup,
    shadow: wgpu::BindGroup,
    instances: wgpu::Buffer,
    vertices: [wgpu::Buffer; 2],
    indices: wgpu::Buffer,
    index_count: u32,
    instance_count: u32,
    sample: wgpu::Buffer,
    bounds: Option<ShadowBounds>,
    casts_shadows: bool,
    cutout: bool,
    wind: [f32; 2],
    visible: std::cell::Cell<bool>,
    pending: std::cell::Cell<Option<History>>,
    retained: std::cell::Cell<Option<History>>,
}

pub(super) fn lease_indices(config: &crate::CookedConfig) -> Vec<Option<usize>> {
    config
        .meshes
        .iter()
        .map(|mesh| {
            let foliage = mesh.foliage.as_ref()?;
            config.leased.iter().position(|lease| {
                lease.name == foliage.wind_mask && lease.dimension == wgpu::TextureDimension::D2
            })
        })
        .collect()
}

fn mask_entry(slot: u32) -> wgpu::BindGroupLayoutEntry {
    binding::texture(
        slot,
        wgpu::ShaderStages::VERTEX,
        wgpu::TextureSampleType::Float { filterable: false },
        wgpu::TextureViewDimension::D2,
    )
}

fn sample_entry(slot: u32) -> wgpu::BindGroupLayoutEntry {
    binding::uniform(
        slot,
        wgpu::ShaderStages::VERTEX_FRAGMENT,
        size_of::<Sample>() as u64,
    )
}

fn material_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = Vec::from(binding::scene_material_entries());
    entries.extend([sample_entry(6), mask_entry(7)]);
    entries
}

const POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2];
const INSTANCE: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32];
fn vertices() -> [Option<wgpu::VertexBufferLayout<'static>>; 3] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &POSITION,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE,
        }),
    ]
}

impl Pipelines {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        target: &super::Target,
        observe_coverage: bool,
    ) -> Self {
        let device = surface.device;
        let forward_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage wind"),
            entries: &material_layout_entries(),
        });
        let shadow_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage Sun caster wind and cutout"),
            entries: &[
                sample_entry(0),
                mask_entry(1),
                binding::texture(
                    2,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::sampler(
                    3,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage forward"),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&forward_group),
            ],
            immediate_size: 0,
        });
        let cooked = cooked_vertex_source(surface.shader_source);
        let source = format!("{}\n{cooked}\n{WIND}\n{FORWARD}", surface.shader_source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage forward"),
            source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
        });
        let forward_pipeline = |label, alpha_cutoff| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("plant_vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &vertices(),
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(target.main.depth()),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(target.main.fragment_entry),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[
                            ("scene_two_sided_material", 1.0),
                            ("scene_alpha_cutoff", alpha_cutoff),
                        ],
                        ..Default::default()
                    },
                    targets: &target.main.color_formats,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            coverage: observe_coverage
                .then(|| coverage::Probe::new(surface, &source))
                .flatten(),
            sun_draws: std::cell::Cell::new(0),
            forward: forward_pipeline("foliage geometry", 0.0),
            cutout: forward_pipeline("foliage cutouts", ALPHA_CUTOFF),
            shadow: surface
                .shadow
                .map(|shadow| Self::caster(device, shadow, &shadow_group)),
            forward_group: forward_group.into_raw(),
            shadow_group: shadow_group.into_raw(),
        }
    }

    fn caster(
        device: &thrum_render::runtime::DeviceSite,
        surface: SceneShadowSurface<'_>,
        group: &wgpu::BindGroupLayout,
    ) -> [wgpu::RenderPipeline; 2] {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage Sun casters"),
            bind_group_layouts: &[Some(surface.view_layout), None, Some(group)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage Sun casters"),
            source: wgpu::ShaderSource::Wgsl(format!("{WIND}\n{SHADOW}").into()),
        });
        [false, true].map(|cutout| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(if cutout {
                    "foliage cutout Sun casters"
                } else {
                    "foliage opaque Sun casters"
                }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("plant_shadow"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &vertices(),
                },
                primitive: super::caster_primitive(),
                depth_stencil: Some(caster_depth(&surface)),
                multisample: wgpu::MultisampleState::default(),
                fragment: cutout.then_some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("plant_shadow_cutout"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("plant_alpha_cutoff", ALPHA_CUTOFF)],
                        ..Default::default()
                    },
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    pub(super) fn bind(
        &self,
        cooked: &CookedPipelines,
        placement: &MeshPlacement,
        mesh: &GpuMesh,
        material: &[wgpu::BindGroupEntry<'_>; 6],
        textures: [&wgpu::TextureView; 2],
    ) -> Batch {
        let foliage = placement.foliage.as_ref().expect("foliage placement");
        let device = &cooked.device;
        let buffer = cooked.buffer(
            "foliage wind sample",
            size_of::<Sample>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let [mask, base] = textures;
        let entries = [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(mask),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(base),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&cooked.sampler),
            },
        ];
        let mut forward_entries = Vec::from(material.clone());
        forward_entries.extend([
            wgpu::BindGroupEntry {
                binding: 6,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(mask),
            },
        ]);
        let forward = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage wind"),
            layout: &self.forward_group,
            entries: &forward_entries,
        });
        let shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage wind and cutout Sun caster"),
            layout: &self.shadow_group,
            entries: &entries,
        });
        let mut bounds: Option<ShadowBounds> = None;
        let pad = Vec3::splat(0.07 * Vec2::from_array(foliage.wind).length() + 0.001);
        let instances: Vec<_> = foliage
            .instances
            .iter()
            .map(|plant| {
                let model = plant.placement().transform;
                if let Some((min, max)) = mesh.caster_box
                    && let Some(plant_bounds) =
                        super::world_caster_bounds(Mat4::from_cols_array_2d(&model), min, max)
                            .and_then(|bounds| bounds.expanded(pad.to_array()))
                {
                    bounds =
                        Some(bounds.map_or(plant_bounds, |current| current.union(plant_bounds)));
                }
                Instance {
                    model,
                    phase: phase(plant.id),
                }
            })
            .collect();
        Batch {
            coverage: self
                .coverage
                .as_ref()
                .map(|probe| probe.bind(device, forward_entries)),
            forward,
            shadow,
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("stable rooted foliage placements"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            vertices: [mesh.positions.clone(), mesh.attributes.clone()],
            indices: mesh.indices.clone(),
            index_count: mesh.index_count,
            instance_count: u32::try_from(instances.len())
                .expect("validated vegetation instance count"),
            sample: buffer,
            bounds,
            casts_shadows: placement.casts_shadows,
            cutout: foliage.cutout,
            wind: foliage.wind,
            visible: std::cell::Cell::new(false),
            pending: std::cell::Cell::new(None),
            retained: std::cell::Cell::new(None),
        }
    }

    pub(super) fn draw(&self, batch: &Batch, pass: &mut wgpu::RenderPass<'_>) {
        if !batch.visible.get() {
            return;
        }
        pass.set_pipeline(if batch.cutout {
            &self.cutout
        } else {
            &self.forward
        });
        pass.set_bind_group(2, &batch.forward, &[]);
        batch.draw(pass);
    }

    pub(super) fn stage_coverage(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        extent: [u32; 2],
        any_visible: bool,
    ) {
        self.sun_draws.set(0);
        if let Some(probe) = &self.coverage {
            probe.stage(encoder, extent, any_visible);
        }
    }

    pub(super) fn coverage_observation(&self) -> Option<crate::FoliageCoverage> {
        self.coverage.as_ref().and_then(coverage::Probe::submitted)
    }

    pub(super) fn draw_coverage(&self, batch: &Batch, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(probe) = self.coverage.as_ref().filter(|probe| probe.raster.get())
            && let Some(group) = batch.coverage.as_ref().filter(|_| batch.visible())
        {
            pass.set_pipeline(&probe.pipeline);
            pass.set_bind_group(2, group, &[]);
            batch.draw(pass);
        }
    }

    pub(super) fn shadow(&self, batch: &Batch, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(pipelines) = self.shadow.as_ref().filter(|_| batch.casts_shadows) else {
            return false;
        };
        pass.set_pipeline(&pipelines[usize::from(batch.cutout)]);
        pass.set_bind_group(2, &batch.shadow, &[]);
        batch.draw(pass);
        self.sun_draws.set(self.sun_draws.get() + 1);
        true
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "rounding a hashed unit phase is intentional"
)]
fn phase(id: u64) -> f32 {
    let mixed = (id ^ (id >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (mixed >> 40) as f32 * (std::f32::consts::TAU / 16_777_216.0)
}

impl Batch {
    pub(super) fn in_caster_view(&self, view: Option<SecondaryShadowCascade>) -> bool {
        view.zip(self.bounds)
            .is_none_or(|(view, bounds)| view.overlaps(bounds))
    }

    pub(super) fn caster_bounds(&self) -> Option<ShadowBounds> {
        self.bounds.filter(|_| self.casts_shadows)
    }

    pub(super) fn stage(&self, queue: &wgpu::Queue, frame: &ContributionFrame) {
        let visible = self
            .bounds
            .is_none_or(|bounds| bounds.overlaps_clip(frame.view_proj));
        let current = History::new(frame, self.wind);
        let previous = self
            .retained
            .get()
            .filter(|past| visible && !frame.history_reset && current.same_timeline(*past));
        let encode = |[x, z, time]: [f32; 3], flag: bool| [x, z, time, f32::from(u8::from(flag))];
        queue.write_buffer(
            &self.sample,
            0,
            bytemuck::bytes_of(&Sample {
                current: encode(current.value, self.cutout),
                previous: previous.map_or([0.0; 4], |past| encode(past.value, true)),
            }),
        );
        self.visible.set(visible);
        self.pending.set(visible.then_some(current));
    }

    pub(super) fn submitted(&self) {
        self.retained.set(self.pending.take());
    }

    pub(super) fn count(&self, draws: &mut crate::FoliageDraws) {
        if self.visible() {
            draws.forward += 1;
            draws.cutout += usize::from(self.cutout);
            draws.instances += u64::from(self.instance_count);
            draws.triangles += u64::from(self.index_count / 3) * u64::from(self.instance_count);
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.visible.get()
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices[0].slice(..));
        pass.set_vertex_buffer(1, self.vertices[1].slice(..));
        pass.set_vertex_buffer(2, self.instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..self.instance_count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn frame(tick: u64, alpha: f32, timeline: u64) -> ContributionFrame {
        ContributionFrame {
            time: EffectTime {
                epoch: 1,
                timeline,
                tick,
                tick_duration: Duration::from_millis(10),
                alpha,
                display_phase: alpha,
                capture: false,
            },
            exposure_side: 0,
            environment: None,
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            render_extent: [1, 1],
            view_uniform_offset: 0,
            camera: [0.; 3],
            sun_casters: None,
            generation: 1,
            history_reset: false,
        }
    }

    #[test]
    fn wind_samples_the_committed_interval_and_rejects_a_different_timeline() {
        let start = History::new(&frame(11, 0.0, 3), [4., 1.]);
        let middle = History::new(&frame(11, 0.5, 3), [4., 1.]);
        let end = History::new(&frame(11, 1.0, 3), [4., 1.]);
        assert!((middle.value[2] - 0.105).abs() < 1e-6);
        assert!(start.value[2] < middle.value[2] && middle.value[2] < end.value[2]);
        assert!(start.same_timeline(end));
        assert!(!end.same_timeline(History::new(&frame(11, 1., 4), [4., 1.])));
    }

    #[test]
    fn independently_seeded_roots_retain_distinct_phases() {
        let ids = [12, 39, 4087, u64::MAX];
        let phases = ids.map(phase);
        for (index, id) in ids.into_iter().enumerate() {
            assert_eq!(phases[index].to_bits(), phase(id).to_bits());
            assert!((0.0..std::f32::consts::TAU).contains(&phases[index]));
            assert!(
                phases[..index]
                    .iter()
                    .all(|other| other.to_bits() != phases[index].to_bits())
            );
        }
    }
}
