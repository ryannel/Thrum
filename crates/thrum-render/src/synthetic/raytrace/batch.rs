//! Ray batch provider entry (seam ruling 3).
//!
//! Callers (such as `LIGHTING`'s probe volume) emit a buffer of [`RayBatchRequest`]
//! records and receive [`RayBatchResult`] records without naming hardware ray queries.
//! `LIGHTING` WP2 supplies the hardware ray-query provider here; `RAY-TRACING` WP11
//! adds the compute tracer behind the same batch entry.

use bytemuck::{Pod, Zeroable};

use super::hit_radiance::HitRadianceProducts;
use crate::atmosphere::EnvironmentProducts;
use crate::binding;
use crate::graph::CompiledPass;
use crate::runtime::DeviceSite;
use crate::shaders::wgsl;
use crate::synthetic::{RenderError, SceneContext};

/// Named GPU pass for probe-volume ray tracing.
pub(crate) const TRACE_PASS: &str = "probe volume ray trace";

/// Uniform header for one batch dispatch (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct RayBatchConfig {
    pub ray_count: u32,
    pub _pad: [u32; 3],
}

/// One ray in a batch request buffer (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct RayBatchRequest {
    pub origin: [f32; 3],
    pub reach: f32,
    pub direction: [f32; 3],
    pub flags: u32,
}

/// One ray's traced result in a batch output buffer (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct RayBatchResult {
    pub radiance: [f32; 3],
    pub distance: f32,
    /// `0` = miss, `1` = front face, `2` = back face.
    pub hit_kind: u32,
    pub _pad: [u32; 3],
}

/// Hardware ray-query batch provider backed by `ray_hit_radiance_raw`.
pub(in crate::synthetic) struct HardwareRayBatch {
    environment: EnvironmentProducts,
    batch_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl HardwareRayBatch {
    /// Prepare a hardware ray-batch compute pipeline.
    ///
    /// `indirect_layout` and `indirect_wgsl` supply the composed indirect-light query
    /// at `@group(3)` (e.g. `probe_irradiance`) and define `ray_hit_indirect_irradiance`.
    pub(in crate::synthetic) fn new(
        device: &DeviceSite,
        environment: EnvironmentProducts,
        hit_radiance: &HitRadianceProducts,
        indirect_layout: &wgpu::BindGroupLayout,
        indirect_wgsl: &str,
    ) -> Self {
        let vis = wgpu::ShaderStages::COMPUTE;
        let batch_entries = [
            binding::uniform(0, vis, size_of::<RayBatchConfig>() as u64),
            binding::storage(1, vis, true, size_of::<RayBatchRequest>() as u64),
            binding::storage(2, vis, false, size_of::<RayBatchResult>() as u64),
        ];
        let batch_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ray batch layout"),
                entries: &batch_entries,
            })
            .into_raw();

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ray batch pipeline layout"),
            bind_group_layouts: &[
                Some(&environment.layout),
                Some(&hit_radiance.layout),
                Some(&batch_layout),
                Some(indirect_layout),
            ],
            immediate_size: 0,
        });

        let hit_source = HitRadianceProducts::shader_source_with_indirect(
            1,
            hit_radiance.sun_optical_depth(),
            indirect_wgsl,
        );
        let source = format!(
            "{}\n{}\n{}\n{}",
            HitRadianceProducts::SHADER_ENABLE,
            environment.shader_source,
            hit_source,
            wgsl!("synthetic/raytrace/batch.wgsl"),
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ray batch compute"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("ray batch trace"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        Self {
            environment,
            batch_layout,
            pipeline,
        }
    }

    pub(in crate::synthetic) fn create_batch_group(
        &self,
        device: &wgpu::Device,
        config: &wgpu::Buffer,
        requests: &wgpu::Buffer,
        results: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray batch bindings"),
            layout: &self.batch_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: config.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: requests.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: results.as_entire_binding(),
                },
            ],
        })
    }

    pub(in crate::synthetic) fn encode(
        &self,
        frame: &mut SceneContext<'_>,
        compiled: &CompiledPass,
        batch_group: &wgpu::BindGroup,
        indirect_group: &wgpu::BindGroup,
        ray_count: u32,
    ) -> Result<(), RenderError> {
        let hit_group = frame.prepared.ray_hit_radiance_group()?;
        let env_group = self
            .environment
            .group(frame.exposure_side)
            .ok_or(RenderError::GraphPassMismatch)?;
        let mut pass = compiled
            .begin_compute(
                frame.encoder,
                frame.generation,
                frame.timings.as_deref_mut(),
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, env_group, &[]);
        pass.set_bind_group(1, &hit_group, &[]);
        pass.set_bind_group(2, batch_group, &[]);
        pass.set_bind_group(3, indirect_group, &[]);
        pass.dispatch_workgroups(ray_count.div_ceil(64), 1, 1);
        Ok(())
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn ray_batch_wgsl_records_match_rust_layout() {
        let source = format!(
            "const RAY_HIT_INV_PI: f32 = 0.31830988618;\n\
             struct RayHitRaw {{ hit: bool, front_face: bool, distance: f32, radiance: vec3<f32> }}\n\
             fn ray_hit_radiance_raw(_o: vec3<f32>, _d: vec3<f32>, _r: f32) -> RayHitRaw {{ return RayHitRaw(false, true, 1.0, vec3(0.0)); }}\n\
             fn environment_diffuse(_n: vec3<f32>) -> vec3<f32> {{ return vec3(0.1); }}\n{}",
            wgsl!("synthetic/raytrace/batch.wgsl"),
        );
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("parse batch.wgsl");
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
            "RayBatchConfig",
            u32::try_from(size_of::<RayBatchConfig>()).unwrap(),
            &[("ray_count", offset_of!(RayBatchConfig, ray_count))],
        );
        check(
            "RayBatchRequest",
            u32::try_from(size_of::<RayBatchRequest>()).unwrap(),
            &[
                ("origin", offset_of!(RayBatchRequest, origin)),
                ("reach", offset_of!(RayBatchRequest, reach)),
                ("direction", offset_of!(RayBatchRequest, direction)),
                ("flags", offset_of!(RayBatchRequest, flags)),
            ],
        );
        check(
            "RayBatchResult",
            u32::try_from(size_of::<RayBatchResult>()).unwrap(),
            &[
                ("radiance", offset_of!(RayBatchResult, radiance)),
                ("distance", offset_of!(RayBatchResult, distance)),
                ("hit_kind", offset_of!(RayBatchResult, hit_kind)),
            ],
        );
    }
}
