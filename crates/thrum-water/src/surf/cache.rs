use super::{SurfGpu, cavity};
use crate::{
    WaterError,
    column::{COMPONENT_LIMIT, Component},
    map_gpu::MapGpu,
};
use bytemuck::{Pod, Zeroable};
use std::sync::{Arc, Mutex};
use thrum_render::{
    binding,
    contribution::{ContributionFrame, EffectAccess, EffectCadence, EffectGraph, EffectPass},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    runtime::DeviceSite,
};
use thrum_sea_model::Spectrum;

pub(crate) const PASS: &str = "surf field cache";
const OUTPUT_BINDING: u32 = 13;
const COMPUTE_SURF_BINDING: u32 = 7;
const GROUP_WIDTH: u32 = 64;
const MAX_SHORE_GRID_SIDE: u32 = 384;
const WORK_COUNTERS: usize = 8;
const WORK_BINDING: u32 = 12;

/// Opt-in readback handle for the most recent submitted surf field.
#[derive(Clone, Default)]
pub struct SurfTap(pub(crate) Arc<Mutex<Option<SurfWitness>>>, pub(crate) bool);

impl SurfTap {
    /// Observe the submitted products without waiting for the GPU.
    /// # Panics
    /// Panics if the witness lock was poisoned.
    pub fn witness(&self) -> Option<SurfWitness> {
        self.0.lock().expect("surf witness").clone()
    }
}

/// The mesh inputs and surf cache consumed by the same submitted surface draw.
#[derive(Clone)]
pub struct SurfWitness {
    /// Rest nodes as x, z, spacing and body slot.
    pub nodes: wgpu::Buffer,
    /// Displacement xyz and 1 plus breaking-face weight (0 outside the bed), then previous
    /// displacement xyz and long-wave variance before the depth limit, then
    /// two words for the short-wave geometry and two packed pairs of
    /// horizontal throw removed by the renderer at coarse spacing. The two
    /// words normally hold current and previous weights as f32. On a
    /// solved plunging section the first packs both weights and left/right
    /// horizon angles divided by π as four unsigned normalized bytes.
    /// The second packs the exit plane as four signed normalized bytes.
    /// On that section only, the fourth float packs metres of material
    /// drift and 1 plus face weight as two half-floats in that order.
    /// Only the prefix with one sample per rest node is part of the mesh witness.
    pub samples: wgpu::Buffer,
    /// World x/z used to place the camera-relative sea nodes.
    pub anchor: [f32; 2],
    /// Optional u32 counters for evaluated mesh nodes, evaluated lattice nodes,
    /// and shore-transform texel reads by footprint: rest, contour, neighbour,
    /// ring edge, previous stage, distant lattice.
    pub work: Option<wgpu::Buffer>,
    /// Number of allocated distant lattice nodes, excluding the size record.
    pub lattice_nodes: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct CacheSettings {
    pub(super) anchor: [f32; 2],
    pub(super) count: u32,
    pub(super) components: u32,
    pub(super) heights: [f32; 4],
    pub(super) chop_dt: [f32; 2],
    pub(super) shore_size: [u32; 2],
    pub(super) camera_planes: [[f32; 4]; 4],
    pub(super) vertical_bounds: [f32; 4],
    pub(super) component_ends: [u32; 4],
    pub(super) shore_features: [u32; 2],
    pub(super) plunge_centre: [f32; 2],
    pub(super) inlet: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CacheSample {
    current: [f32; 4],
    previous: [f32; 4],
    film: [u32; 2],
    unresolved_throw: [u32; 2],
}

pub(crate) struct Cache {
    settings: wgpu::Buffer,
    components: wgpu::Buffer,
    samples: wgpu::Buffer,
    chart: Option<cavity::Chart>,
    coating_nodes: u32,
    work: Option<wgpu::Buffer>,
    group: wgpu::BindGroup,
    pipeline: thrum_render::runtime::ComputePipeline,
    count: u32,
    dispatch_count: u32,
    shore_size: [u32; 2],
    distant_foam: bool,
    pub(crate) plunge_centre: [f32; 2],
    recorded_anchor: [f32; 2],
}

impl Cache {
    pub(crate) fn new(
        (device, queue): (&DeviceSite, &wgpu::Queue),
        map: &MapGpu,
        (surf, section): (&SurfGpu, Option<&thrum_water_model::BreakerRun>),
        (mesh, plunge_centre): (&wgpu::Buffer, [f32; 2]),
        count: u32,
        shore_lattice: Option<([usize; 2], bool)>,
        measure_work: bool,
    ) -> Result<Self, WaterError> {
        use wgpu::BufferUsages as Usage;
        let stride = size_of::<CacheSample>() as u64;
        let sample_limit = device.limits().max_storage_buffer_binding_size;
        let mesh_bytes = u64::from(count) * stride;
        if mesh_bytes.max(mesh.size()) > sample_limit {
            return Err(WaterError::UnsupportedMap(
                "surf field cache exceeds storage binding limits",
            ));
        }
        let distant_foam = shore_lattice.is_some_and(|(_, foam)| foam);
        let shore_size = shore_lattice
            .map(|(size, _)| {
                size.map(|side| {
                    u32::try_from(side)
                        .unwrap_or(u32::MAX)
                        .min(MAX_SHORE_GRID_SIDE)
                })
            })
            .filter(|[w, h]| mesh_bytes + u64::from(w * h + 1) * stride <= sample_limit)
            .unwrap_or_default();
        let shore_count = shore_size[0] * shore_size[1];
        let dispatch_count = count + shore_count + u32::from(shore_count > 0);
        let bytes = u64::from(dispatch_count) * stride;
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let settings = buffer(
            "surf field settings",
            size_of::<CacheSettings>() as u64,
            Usage::UNIFORM | Usage::COPY_DST,
        );
        let components = buffer(
            "surf field components",
            (COMPONENT_LIMIT * size_of::<Component>()) as u64,
            Usage::STORAGE | Usage::COPY_DST,
        );
        // The moving samples keep their layout and dispatch. The immutable
        // distance field fits in the same read-only surface binding.
        let chart = section
            .and_then(cavity::Chart::new)
            .filter(|c| bytes + stride * c.nodes() as u64 <= sample_limit);
        // The film reads immutable bit sets beside the cavity. Preserve
        // the old layout and regular film if the binding is already full.
        let used = bytes + stride * chart.as_ref().map_or(0, cavity::Chart::nodes) as u64;
        let coating = section
            .filter(|_| distant_foam)
            .and_then(super::drain::records)
            .filter(|bits| used + size_of_val(bits.as_slice()) as u64 <= sample_limit);
        let coating_bytes = coating
            .as_ref()
            .map_or(0, |bits| size_of_val(bits.as_slice()) as u64);
        let coating_nodes = u32::try_from(coating_bytes / stride).expect("bounded film masks");
        let mut usage = Usage::STORAGE | Usage::COPY_SRC;
        if chart.is_some() || coating.is_some() {
            usage |= Usage::COPY_DST;
        }
        let samples = buffer(PASS, used + coating_bytes, usage);
        if let Some(bits) = coating {
            queue.write_buffer(&samples, bytes, bytemuck::cast_slice(&bits));
        }
        if let Some(chart) = &chart {
            let records = chart.pack(section.expect("chart around strike"));
            assert_eq!(records.len() as u64, used - bytes);
            queue.write_buffer(&samples, bytes + coating_bytes, &records);
        }
        let work = measure_work.then(|| {
            buffer(
                "surf field work counts",
                (WORK_COUNTERS * size_of::<u32>()) as u64,
                Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST,
            )
        });
        let compute = wgpu::ShaderStages::COMPUTE;
        let mut layout_entries = vec![
            binding::uniform(0, compute, settings.size()),
            binding::storage(1, compute, true, mesh.size()),
            binding::storage(2, compute, true, components.size()),
            binding::storage(3, compute, false, samples.size()),
        ];
        layout_entries.extend(map.bindings(compute));
        layout_entries.extend(map.hollows_bindings(compute));
        layout_entries.extend(SurfGpu::layout(COMPUTE_SURF_BINDING, compute));
        if let Some(work) = &work {
            layout_entries.push(binding::storage(WORK_BINDING, compute, false, work.size()));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &layout_entries,
        });
        let view = map.view();
        let mut entries: Vec<_> = [&settings, mesh, &components, &samples]
            .into_iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: u32::try_from(binding).expect("four bindings"),
                resource: buffer.as_entire_binding(),
            })
            .collect();
        entries.extend(map.entries(&view));
        entries.extend(map.hollows_entry());
        entries.extend(surf.entries(COMPUTE_SURF_BINDING));
        if let Some(work) = &work {
            entries.push(wgpu::BindGroupEntry {
                binding: WORK_BINDING,
                resource: work.as_entire_binding(),
            });
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &layout,
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let source = Self::compute_source(measure_work, map.sampling_source(0), surf.features());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("fill_surf_cache"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Ok(Self {
            settings,
            components,
            samples,
            work,
            group,
            pipeline,
            count,
            dispatch_count,
            chart,
            coating_nodes,
            shore_size,
            distant_foam,
            plunge_centre,
            recorded_anchor: [0.0; 2],
        })
    }

    pub(crate) fn cavity(&self, time: f64) -> [[f32; 4]; 2] {
        self.chart
            .as_ref()
            .map_or([[0.; 4]; 2], |c| c.parameters(time))
    }

    pub(crate) fn coating_read(&self, read: &EffectAccess) -> Option<EffectAccess> {
        (self.coating_nodes > 0).then(|| {
            let stride = size_of::<CacheSample>() as u64;
            let start = u64::from(self.dispatch_count) * stride;
            EffectAccess {
                range: start..start + u64::from(self.coating_nodes) * stride,
                ..read.clone()
            }
        })
    }

    pub(crate) fn declare(&self, graph: &mut EffectGraph) -> EffectAccess {
        let read = EffectAccess {
            resource: graph.resources.len(),
            range: 0..self.samples.size(),
            kind: AccessKind::StorageRead,
            view: None,
            history: None,
        };
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.samples.size(),
                usage: self.samples.usage(),
            },
            if self.chart.is_some() || self.coating_nodes > 0 {
                ResourceScope::Persistent {
                    owner: 0x7368_6565,
                    epoch: 0,
                    initialized: true,
                }
            } else {
                ResourceScope::Transient
            },
        ));
        graph.passes.push(EffectPass {
            name: PASS.into(),
            cadence: EffectCadence::EveryFrame,
            async_eligible: false,
            accesses: vec![EffectAccess {
                kind: AccessKind::StorageWrite,
                range: 0..u64::from(self.dispatch_count) * size_of::<CacheSample>() as u64,
                ..read.clone()
            }],
        });
        read
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded frame interval and choppiness use GPU f32"
    )]
    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        (spectrum, inlet): (&Spectrum, [[f32; 4]; 4]),
        heights: [f32; 4],
        frame: &ContributionFrame,
        (bounds, reach, show_breaking_index, reduced): (Option<[f32; 3]>, f32, bool, bool),
        [time, dt, chop]: [f64; 3],
    ) {
        let anchor = [frame.camera[0], frame.camera[2]];
        self.recorded_anchor = anchor;
        let matrix = glam::Mat4::from_cols_array_2d(&frame.view_proj);
        let (camera_planes, vertical_bounds) = if let Some([low, high, horizontal]) = bounds {
            let [x, y, _, w] = std::array::from_fn(|row| matrix.row(row));
            let planes = [w + x, w - x, w + y, w - y].map(|plane| plane.to_array());
            (planes, [low, high, 1.0, horizontal])
        } else if reach.is_finite() && reach >= 0.0 {
            // A wake can change the height of any point. Keep the entire
            // column at each surviving place, including the lens at the apex.
            (
                crate::prepare::support::View::horizontal_planes(matrix),
                [0.0, 0.0, 2.0, reach],
            )
        } else {
            ([[0.0; 4]; 4], [0.0; 4])
        };
        let mut active = 0;
        let mut components = [Component::zeroed(); COMPONENT_LIMIT];
        for component in spectrum.long.iter().filter(|wave| wave.amplitude > 0.0) {
            components[active] = Component::at(component, anchor, time);
            active += 1;
        }
        let bank = |component: &Component| {
            let wavelength = std::f32::consts::TAU * component.inverse_k;
            if (20.0..=640.0).contains(&wavelength) {
                component.shore_sector as usize / 2
            } else {
                4
            }
        };
        components[..active].sort_by_key(bank);
        let component_ends = std::array::from_fn(|which| {
            u32::try_from(
                components[..active].partition_point(|component| bank(component) <= which),
            )
            .expect("validated spectrum")
        });
        let count = u32::try_from(active).expect("validated spectrum");
        queue.write_buffer(
            &self.settings,
            0,
            bytemuck::bytes_of(&CacheSettings {
                anchor,
                count: self.count,
                components: count,
                heights,
                chop_dt: [chop as f32, dt as f32],
                shore_size: self.shore_size,
                camera_planes,
                vertical_bounds,
                component_ends,
                inlet,
                shore_features: [
                    u32::from(self.distant_foam) | (u32::from(show_breaking_index) << 1),
                    u32::from(reduced),
                ],
                plunge_centre: self.plunge_centre,
            }),
        );
        if active != 0 {
            queue.write_buffer(
                &self.components,
                0,
                bytemuck::cast_slice(&components[..active]),
            );
        }
        if let Some(work) = &self.work {
            queue.write_buffer(work, 0, bytemuck::bytes_of(&[0_u32; WORK_COUNTERS]));
        }
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(self.dispatch_count.div_ceil(GROUP_WIDTH), 1, 1);
    }

    pub(super) fn compute_source(
        measure_work: bool,
        map_source: String,
        features: super::SurfFeatures,
    ) -> String {
        let observer = if measure_work {
            format!(
                "@group(0) @binding({WORK_BINDING}) var<storage, read_write> work: array<atomic<u32>>;
                 fn cache_observe(index: u32, count: u32) {{ atomicAdd(&work[index], count); }}\n"
            )
        } else {
            "fn cache_observe(_index: u32, _count: u32) {}\n".to_owned()
        };
        map_source
            + include_str!("../column/records.wgsl")
            + &SurfGpu::source(0, COMPUTE_SURF_BINDING, features)
            + &Self::ring_source(true, false)
            + &observer
            + include_str!("cache.wgsl")
            + include_str!("cache_moments.wgsl")
    }

    pub(crate) fn ring_source(enabled: bool, tidal: bool) -> String {
        let [tidal_half, tidal_one, tidal_two, tidal_four] = crate::prepare::TIDAL_RING_HALF_WIDTHS;
        let radius = crate::prepare::SEA_RING_HALF_WIDTH;
        let fine_radius = crate::prepare::SURF_FINE_RING_HALF_WIDTH;
        let plunge_radius = crate::prepare::PLUNGE_RING_HALF_WIDTH;
        let half_metre_radius = crate::prepare::SURF_HALF_METRE_RING_HALF_WIDTH;
        let reduced_radius = crate::prepare::REDUCED_SURF_HALF_WIDTH;
        let metre_radius = crate::prepare::SURF_METRE_RING_HALF_WIDTH;
        let two_metre_radius = crate::prepare::SURF_TWO_METRE_RING_HALF_WIDTH;
        let four_metre_radius = crate::prepare::SURF_FOUR_METRE_RING_HALF_WIDTH;
        let eight_metre_radius = crate::prepare::SURF_EIGHT_METRE_RING_HALF_WIDTH;
        format!(
            "const SURF_CACHE_ENABLED: bool = {enabled};\nconst SURF_GRID_RADIUS = {radius}u;\n\
             fn sea_grid_radius(spacing: f32) -> u32 {{
                 if SURF_CACHE_ENABLED {{
                     if spacing < 0.25 {{ return {plunge_radius}u; }}
                     if spacing == 0.25 {{ return {fine_radius}u; }}
                     if spacing == 0.5 {{ return {half_metre_radius}u; }}
                     if spacing == 1.0 {{ return {metre_radius}u; }}
                     if spacing == 2.0 {{ return {two_metre_radius}u; }}
                     if spacing == 4.0 {{ return {four_metre_radius}u; }}
                     if spacing == 8.0 {{ return {eight_metre_radius}u; }}
                 }}
                 if {tidal} {{
                     if spacing == 0.5 {{ return {tidal_half}u; }}
                     if spacing == 1.0 {{ return {tidal_one}u; }}
                     if spacing == 2.0 {{ return {tidal_two}u; }}
                     if spacing == 4.0 {{ return {tidal_four}u; }}
                 }}
                 return SURF_GRID_RADIUS;
             }}\n\
             fn ring_edge(spacing: f32, reduced: bool) -> f32 {{
                 if SURF_CACHE_ENABLED && reduced && spacing == 0.5 {{ return {reduced_radius}.0; }}
                 return f32(sea_grid_radius(spacing));
             }}
             fn sea_inner_radius(spacing: f32, reduced: bool, plunging: bool) -> f32 {{
                 if spacing <= select(0.25, 0.0625, plunging) {{ return 0.0; }}
                 return 0.5 * ring_edge(spacing * 0.5,reduced);
             }}\n"
        )
    }

    pub(crate) fn source(cache: Option<&Self>, tidal: bool) -> String {
        let enabled = cache.is_some();
        let shore = cache.is_some_and(|cache| cache.shore_size[0] > 0);
        let tail = cache
            .and_then(|c| c.chart.as_ref())
            .map_or(0, cavity::Chart::nodes);
        let fixed = cavity::NODES;
        let coating = cache.map_or(0, |c| c.coating_nodes);
        let film = if coating > 0 {
            include_str!("drain.wgsl")
        } else {
            "fn shore_coating(_p:vec2<f32>, _level:f32, _sine:f32, regular:f32)->f32 {return regular;}\n"
        };
        Self::ring_source(enabled, tidal)
            + &format!(
                "const CAVITY_NODES: u32 = {tail}u;\nconst CAVITY_FIXED: u32 = {fixed}u;\nconst COATING_NODES: u32 = {coating}u;\n"
            )
            + include_str!("inlet.wgsl")
            + film
            + &format!("const SURF_SHORE_GRID_ENABLED: bool = {shore};\n")
            + if enabled {
                concat!(
                    include_str!("front.wgsl"),
                    include_str!("render.wgsl"),
                    include_str!("cavity.wgsl")
                )
            } else {
                "fn cavity_delay(_s:f32)->vec2<f32> {return vec2(0.0);}
                 fn cavity_read(_p:vec3<u32>)->mat2x4<f32> {return mat2x4<f32>();}
                 fn cavity_labels(_p:vec3<u32>)->mat2x4<f32> {return mat2x4<f32>();}
                 fn surf_current(_index: u32) -> vec4<f32> { return vec4(0.0); }
                 fn surf_previous(_index: u32) -> vec4<f32> { return vec4(0.0); }
                 fn surf_short_weights(_index: u32, _plunge: bool) -> vec2<f32> { return vec2(1.0); }
                 fn surf_drift(_index:u32)->f32 {return 0.0;}
                 fn surf_horizons(_index: u32) -> vec2<f32> { return vec2(0.0); }
                 fn surf_exit_plane(_index: u32) -> vec4<f32> { return vec4(0.0); }
                 fn surf_shore_face(_point: vec2<f32>) -> f32 { return 0.0; }
                 fn surf_breaking_index(_point: vec2<f32>) -> f32 { return 0.0; }"
            }
    }

    pub(crate) fn surface_binding(&self) -> wgpu::BindGroupLayoutEntry {
        binding::storage(
            OUTPUT_BINDING,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            true,
            self.samples.size(),
        )
    }

    pub(crate) fn surface_entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: OUTPUT_BINDING,
            resource: self.samples.as_entire_binding(),
        }
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.samples.size()
            + self.settings.size()
            + self.components.size()
            + self.work.as_ref().map_or(0, wgpu::Buffer::size)
    }

    pub(crate) fn witness(&self, mesh: &wgpu::Buffer) -> SurfWitness {
        SurfWitness {
            nodes: mesh.clone(),
            samples: self.samples.clone(),
            anchor: self.recorded_anchor,
            work: self.work.clone(),
            lattice_nodes: self.shore_size.into_iter().product(),
        }
    }
}
