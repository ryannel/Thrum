//! Radiance at a hit: hit table, lent bindings, single WGSL shading operation,
//! and the traced reflection diagnostic view.

use std::collections::HashMap;

use super::RayMotion;
use super::normals::RayNormals;
use crate::atmosphere::EnvironmentProducts;
use crate::binding;
use crate::capabilities::RayProvider;
use crate::contribution::{QualityInvalidation, QualityKnob, QualitySettings};
use crate::graph::{CompiledPass, GraphColorAttachment};
use crate::records::{RayHitConfig, RayHitRecord, RayNode, RayThing};
use crate::runtime::DeviceSite;
use crate::shaders::wgsl;
use crate::synthetic::cluster::HIT_LAMP_LANES;
use crate::synthetic::{RenderError, SCENE_FORMAT, SceneContext};

const NO_NORMALS: u32 = u32::MAX;
const INITIAL_NORMAL_CAPACITY: usize = 4096;

/// Read-only radiance-at-a-hit products lent to an asking contribution.
///
/// The contribution composes [`Self::SHADER_ENABLE`] at the top of its shader,
/// includes cloud-aware [`crate::atmosphere::EnvironmentProducts::shader_source`]
/// at group 0 (from [`crate::contribution::SceneSurface::environment_products_with_cloud`]
/// or [`crate::contribution::SceneSurface::environment_products_for_receiver`]),
/// appends [`Self::shader_source`] at a group index of its choice, and binds the
/// current frame's group from [`Self::group`] against [`Self::layout`].
#[derive(Clone, Debug)]
pub struct HitRadianceProducts {
    /// Bind group layout for the scene structure, hit table, normal pool and config uniform.
    pub layout: wgpu::BindGroupLayout,
    entries: Vec<wgpu::BindGroupLayoutEntry>,
    sun_optical_depth: bool,
    provider: RayProvider,
    group_handle: std::sync::Arc<std::sync::Mutex<Option<wgpu::BindGroup>>>,
}

/// The light at a hit that comes from everywhere at once, for a scene without probes.
const OPEN_SKY: &str = "fn ray_hit_indirect_irradiance(_world_point: vec3<f32>, world_normal: vec3<f32>, _seen_from: vec3<f32>) -> vec3<f32> { return environment_diffuse(world_normal); }\n";

impl HitRadianceProducts {
    /// WGSL extension directive that must appear at the top of any shader composing
    /// [`Self::shader_source`].
    pub const SHADER_ENABLE: &'static str = "enable wgpu_ray_query;\n";

    /// Entries of [`Self::layout`], for checking pipeline layouts against device limits.
    #[must_use]
    pub fn layout_entries(&self) -> &[wgpu::BindGroupLayoutEntry] {
        &self.entries
    }

    /// Current frame's bind group for [`Self::layout`], populated by the scene's
    /// structure build pass before any after-opaque pass records.
    #[must_use]
    pub fn group(&self) -> Option<wgpu::BindGroup> {
        self.group_handle.lock().ok()?.clone()
    }

    /// WGSL library defining `RayHitRadiance`, `ray_hit_origin_lift` and
    /// `ray_hit_radiance(origin, direction, reach)` bound at `@group(group)`.
    ///
    /// Expects cloud-aware [`crate::atmosphere::EnvironmentProducts`] at group 0
    /// (from [`crate::contribution::SceneSurface::environment_products_with_cloud`]
    /// or [`crate::contribution::SceneSurface::environment_products_for_receiver`])
    /// so `cloud_factor(world_point)` is in scope whenever the scene has a
    /// `sun_optical_depth` provider.
    #[must_use]
    pub fn shader_source(&self, group: u32) -> String {
        Self::shader_source_for(group, self.sun_optical_depth)
    }

    pub(crate) fn shader_source_for(group: u32, sun_optical_depth: bool) -> String {
        Self::shader_source_with_indirect(RayProvider::Hardware, group, sun_optical_depth, OPEN_SKY)
    }

    /// Compose `hit_radiance.wgsl` with what answers its rays and a custom
    /// `ray_hit_indirect_irradiance(world_point, world_normal, seen_from)` helper (e.g. reading the probe
    /// volume).
    pub(crate) fn shader_source_with_indirect(
        provider: RayProvider,
        group: u32,
        sun_optical_depth: bool,
        indirect_helper: &str,
    ) -> String {
        let cloud_helper = if sun_optical_depth {
            "fn ray_hit_cloud_factor(world_point: vec3<f32>) -> f32 { return cloud_factor(world_point); }\n"
        } else {
            "fn ray_hit_cloud_factor(_world_point: vec3<f32>) -> f32 { return 1.0; }\n"
        };
        let (rays, scene) = match provider {
            RayProvider::Hardware => (
                wgsl!("synthetic/raytrace/hardware.wgsl"),
                [
                    "var ray_hit_structure: acceleration_structure",
                    "var<storage, read> ray_hit_records: array<RayHitRecord>",
                    "var<storage, read> ray_hit_normals: array<u32>",
                ],
            ),
            RayProvider::Compute => (
                wgsl!("synthetic/raytrace/compute/trace.wgsl"),
                [
                    "var<storage, read> ray_nodes: array<RayNode>",
                    "var<storage, read> ray_things: array<RayThing>",
                    "var<storage, read> ray_triangles: array<array<vec4<f32>, 3>>",
                ],
            ),
        };
        let bindings: Vec<String> = scene
            .into_iter()
            .chain(["var<uniform> ray_hit_config: RayHitConfig"])
            .enumerate()
            .map(|(at, bound)| format!("@group({group}) @binding({at}) {bound};\n"))
            .collect();
        let bindings = bindings.concat();
        let lamp_body = wgsl!("synthetic/lamp_shadows/body.wgsl");
        let body = wgsl!("synthetic/raytrace/hit_radiance.wgsl");
        format!("{cloud_helper}{indirect_helper}{bindings}{lamp_body}{body}{rays}")
    }

    pub(crate) fn provider(&self) -> RayProvider {
        self.provider
    }

    pub(crate) fn sun_optical_depth(&self) -> bool {
        self.sun_optical_depth
    }
}

pub(in crate::synthetic) struct HitRadianceState {
    pub(in crate::synthetic) settings: QualitySettings,
    pub(super) layout: wgpu::BindGroupLayout,
    entries: Vec<wgpu::BindGroupLayoutEntry>,
    pub(super) config: wgpu::Buffer,
    /// The lamps that light a hit, packed, and how many there are.
    pub(in crate::synthetic) lamps: ([[f32; 4]; HIT_LAMP_LANES], u32),
    sun_optical_depth: bool,
    provider: RayProvider,
    pub(super) group_handle: std::sync::Arc<std::sync::Mutex<Option<wgpu::BindGroup>>>,
}

impl HitRadianceState {
    pub(in crate::synthetic) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        provider: RayProvider,
        sun_optical_depth: bool,
    ) -> Self {
        let settings = QualitySettings::new(vec![QualityKnob {
            name: "ray hit Sun shadow".into(),
            effect: "Trace a Sun shadow ray at each reflected hit (1 = on, 0 = off)",
            value: 1,
            range: 0..=1,
            invalidation: QualityInvalidation::None,
            governor_steps: None,
        }])
        .expect("valid ray hit Sun shadow control");
        let config = |visibility| binding::uniform(3, visibility, size_of::<RayHitConfig>() as u64);
        let entries = match provider {
            RayProvider::Hardware => {
                let visibility = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
                vec![
                    binding::acceleration_structure(0, visibility),
                    binding::storage(1, visibility, true, size_of::<RayHitRecord>() as u64),
                    binding::storage(2, visibility, true, size_of::<u32>() as u64),
                    config(visibility),
                ]
            }
            RayProvider::Compute => {
                let visibility = wgpu::ShaderStages::COMPUTE;
                vec![
                    binding::storage(0, visibility, true, size_of::<RayNode>() as u64),
                    binding::storage(1, visibility, true, size_of::<RayThing>() as u64),
                    binding::storage(2, visibility, true, super::compute::TRIANGLE_BYTES as u64),
                    config(visibility),
                ]
            }
        };
        let layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ray hit radiance layout"),
                entries: &entries,
            })
            .into_raw();
        let config = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ray hit radiance config"),
            size: size_of::<RayHitConfig>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial = RayHitConfig {
            view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            flags: [1, 0, 0, 0],
            lamps: [[0.0; 4]; HIT_LAMP_LANES],
        };
        queue.write_buffer(&config, 0, bytemuck::bytes_of(&initial));
        Self {
            settings,
            layout,
            entries,
            config,
            lamps: ([[0.0; 4]; HIT_LAMP_LANES], 0),
            sun_optical_depth,
            provider,
            group_handle: std::sync::Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub(in crate::synthetic) fn trace_sun_shadow(&self) -> bool {
        self.settings.knobs()[0].value != 0
    }

    pub(in crate::synthetic) fn products(&self) -> HitRadianceProducts {
        HitRadianceProducts {
            layout: self.layout.clone(),
            entries: self.entries.clone(),
            sun_optical_depth: self.sun_optical_depth,
            provider: self.provider,
            group_handle: std::sync::Arc::clone(&self.group_handle),
        }
    }
}

/// Send what every ray of this picture reads. `root` is the node that a shader's rays start from.
pub(super) fn write_config(
    queue: &wgpu::Queue,
    state: &HitRadianceState,
    view_proj: [[f32; 4]; 4],
    root: u32,
) {
    let config = RayHitConfig {
        view_proj,
        flags: [u32::from(state.trace_sun_shadow()), state.lamps.1, root, 0],
        lamps: state.lamps.0,
    };
    queue.write_buffer(&state.config, 0, bytemuck::bytes_of(&config));
}

pub(super) struct HitTable {
    records: wgpu::Buffer,
    record_capacity: usize,
    staging: Vec<RayHitRecord>,
    normals: wgpu::Buffer,
    normal_capacity: usize,
    normal_offsets: HashMap<u64, u32>,
    normal_cpu: Vec<u32>,
    group: Option<wgpu::BindGroup>,
}

impl HitTable {
    pub(super) fn new(device: &wgpu::Device, initial_instances: usize) -> Self {
        let record_capacity = initial_instances.max(16);
        let records = create_record_buffer(device, record_capacity);
        let normals = create_normal_buffer(device, INITIAL_NORMAL_CAPACITY);
        Self {
            records,
            record_capacity,
            staging: Vec::with_capacity(record_capacity),
            normals,
            normal_capacity: INITIAL_NORMAL_CAPACITY,
            normal_offsets: HashMap::new(),
            normal_cpu: Vec::with_capacity(INITIAL_NORMAL_CAPACITY),
            group: None,
        }
    }

    pub(super) fn invalidate_group(&mut self) {
        self.group = None;
    }

    pub(super) fn clear_staging(&mut self) {
        self.staging.clear();
    }

    pub(super) fn push_instance(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (color, (emission, lamp)): ([f32; 3], ([f32; 3], bool)),
        motion: RayMotion,
        normals: Option<&RayNormals>,
    ) {
        let normal_offset = normals.map_or(NO_NORMALS, |n| self.intern_normals(device, queue, n));
        self.staging.push(RayHitRecord {
            color,
            normal_offset,
            emission,
            flags: u32::from(normals.is_some_and(RayNormals::is_sheet))
                | u32::from(lamp) << 1
                | motion.flags(),
        });
    }

    fn intern_normals(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        normals: &RayNormals,
    ) -> u32 {
        if let Some(&offset) = self.normal_offsets.get(&normals.id()) {
            return offset;
        }
        let packed = normals.packed();
        if packed.is_empty() {
            return NO_NORMALS;
        }
        let offset = self.normal_cpu.len();
        let Ok(offset_u32) = u32::try_from(offset) else {
            return NO_NORMALS;
        };
        self.normal_cpu.extend_from_slice(packed);
        self.normal_offsets.insert(normals.id(), offset_u32);
        if self.normal_cpu.len() > self.normal_capacity {
            self.normal_capacity = self.normal_cpu.len().next_power_of_two();
            self.normals = create_normal_buffer(device, self.normal_capacity);
            queue.write_buffer(&self.normals, 0, bytemuck::cast_slice(&self.normal_cpu));
            self.group = None;
        } else {
            queue.write_buffer(
                &self.normals,
                (offset * size_of::<u32>()) as u64,
                bytemuck::cast_slice(packed),
            );
        }
        offset_u32
    }

    pub(super) fn upload_and_bind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tlas: &wgpu::Tlas,
        state: &HitRadianceState,
        view_proj: [[f32; 4]; 4],
    ) {
        let count = self.staging.len();
        if count > self.record_capacity {
            self.record_capacity = count.next_power_of_two();
            self.records = create_record_buffer(device, self.record_capacity);
            self.group = None;
        }
        if !self.staging.is_empty() {
            queue.write_buffer(&self.records, 0, bytemuck::cast_slice(&self.staging));
        }
        write_config(queue, state, view_proj, 0);
        if self.group.is_none() {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ray hit radiance"),
                layout: &state.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: tlas.as_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.records.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.normals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: state.config.as_entire_binding(),
                    },
                ],
            });
            if let Ok(mut slot) = state.group_handle.lock() {
                *slot = Some(group.clone());
            }
            self.group = Some(group);
        }
    }

    pub(super) fn group(&self) -> Option<&wgpu::BindGroup> {
        self.group.as_ref()
    }
}

fn create_record_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ray hit records"),
        size: (capacity.max(1) * size_of::<RayHitRecord>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_normal_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ray hit normals"),
        size: (capacity.max(1) * size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Primary-ray diagnostic view shaded by `ray_hit_radiance` into the pre-tone scene target.
pub(in crate::synthetic) struct TracedReflectionView {
    environment: EnvironmentProducts,
    pipeline: crate::runtime::RenderPipeline,
}

impl TracedReflectionView {
    pub(in crate::synthetic) fn new(
        device: &DeviceSite,
        environment: EnvironmentProducts,
        hit_radiance: &HitRadianceProducts,
        view_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("traced reflection view pipeline layout"),
            bind_group_layouts: &[
                Some(&environment.layout),
                Some(&hit_radiance.layout),
                Some(view_layout),
            ],
            immediate_size: 0,
        });
        let shader = crate::shaders::compile_ray_reflection_view(
            device,
            &environment.shader_source,
            &hit_radiance.shader_source(1),
        );
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("traced reflection view"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            environment,
            pipeline,
        }
    }

    pub(in crate::synthetic) fn encode(
        &self,
        frame: &mut SceneContext<'_>,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let prepared = frame.prepared;
        let hit_group = prepared.ray_hit_radiance_group()?;
        let env_group = self
            .environment
            .group(frame.exposure_side)
            .ok_or(RenderError::GraphPassMismatch)?;
        let target = frame.target;
        let (resource, view) =
            crate::synthetic::camera_bloom::before_chain(frame.graph_ids, target);
        let mut pass = compiled
            .begin_render(
                frame.encoder,
                [Some(GraphColorAttachment {
                    resource,
                    range: 0..1,
                    view,
                    clear: wgpu::Color::BLACK,
                })],
                None,
                frame.generation,
                frame.timings.as_deref_mut(),
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let offset = prepared.view_stride * u32::from(target.frame_revision & 1 != 0);
        let offsets = [offset, 0];
        let count = 1 + usize::from(prepared.bucket_route.is_some());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, env_group, &[]);
        pass.set_bind_group(1, &hit_group, &[]);
        pass.set_bind_group(2, &target.view_bind_group, &offsets[..count]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn hit_radiance_wgsl_records_match_rust_layout() {
        let source = format!(
            "enable wgpu_ray_query;\n\
             fn environment_sun_direction() -> vec3<f32> {{ return vec3(0.0, 1.0, 0.0); }}\n\
             fn sun_irradiance(_p: vec3<f32>) -> vec3<f32> {{ return vec3(1.0); }}\n\
             fn ray_hit_cloud_factor(_p: vec3<f32>) -> f32 {{ return 1.0; }}\n\
             fn environment_diffuse(_n: vec3<f32>) -> vec3<f32> {{ return vec3(0.1); }}\n\
             fn ray_hit_indirect_irradiance(_p: vec3<f32>, n: vec3<f32>, _o: vec3<f32>) -> vec3<f32> {{ return environment_diffuse(n); }}\n\
             struct AerialSample {{ scatter: vec4<f32>, transmission: vec3<f32>, night: f32 }}\n\
             fn aerial_sample(_d: f32, _uv: vec2<f32>) -> AerialSample {{ return AerialSample(vec4(0.0), vec3(1.0), 0.0); }}\n\
             fn aerial_radiance(_s: vec3<f32>) -> vec3<f32> {{ return vec3(0.0); }}\n\
             fn environment_storage_scale() -> f32 {{ return 1.0; }}\n\
             @group(1) @binding(0) var ray_hit_structure: acceleration_structure;\n\
             @group(1) @binding(1) var<storage, read> ray_hit_records: array<RayHitRecord>;\n\
             @group(1) @binding(2) var<storage, read> ray_hit_normals: array<u32>;\n\
             @group(1) @binding(3) var<uniform> ray_hit_config: RayHitConfig;\n{}{}{}",
            wgsl!("synthetic/lamp_shadows/body.wgsl"),
            wgsl!("synthetic/raytrace/hit_radiance.wgsl"),
            wgsl!("synthetic/raytrace/hardware.wgsl")
        );
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("parse hit_radiance.wgsl");
        let mut layouter = wgpu::naga::proc::Layouter::default();
        layouter
            .update(module.to_ctx())
            .expect("compute WGSL layouts");

        let check = |name: &str, expected_size: u32, expected_offsets: &[(&str, usize)]| {
            let (handle, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("missing WGSL struct {name}"));
            assert_eq!(layouter[handle].size, expected_size, "{name} size mismatch");
            let wgpu::naga::TypeInner::Struct { members, .. } = &ty.inner else {
                panic!("{name} is not a struct");
            };
            for &(field, expected) in expected_offsets {
                let member = members
                    .iter()
                    .find(|m| m.name.as_deref() == Some(field))
                    .unwrap_or_else(|| panic!("missing {name}.{field}"));
                assert_eq!(member.offset as usize, expected, "{name}.{field} offset");
            }
        };

        check(
            "RayHitRecord",
            u32::try_from(size_of::<RayHitRecord>()).expect("RayHitRecord size fits u32"),
            &[
                ("color", offset_of!(RayHitRecord, color)),
                ("normal_offset", offset_of!(RayHitRecord, normal_offset)),
                ("emission", offset_of!(RayHitRecord, emission)),
                ("flags", offset_of!(RayHitRecord, flags)),
            ],
        );
        check(
            "RayHitConfig",
            u32::try_from(size_of::<RayHitConfig>()).expect("RayHitConfig size fits u32"),
            &[
                ("view_proj", offset_of!(RayHitConfig, view_proj)),
                ("flags", offset_of!(RayHitConfig, flags)),
                ("lamps", offset_of!(RayHitConfig, lamps)),
            ],
        );

        let env_lib = crate::atmosphere::products::library(false);
        let reflection_src = format!(
            "{}\n{}\n{}\n{}\n{}",
            HitRadianceProducts::SHADER_ENABLE,
            wgsl!("records/view_aux.wgsl"),
            env_lib,
            HitRadianceProducts::shader_source_for(1, false),
            wgsl!("synthetic/raytrace/view_reflection.wgsl"),
        );
        let parsed = wgpu::naga::front::wgsl::parse_str(&reflection_src)
            .expect("parse traced reflection view WGSL");
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator
            .validate(&parsed)
            .expect("validate traced reflection view WGSL");
    }
}
