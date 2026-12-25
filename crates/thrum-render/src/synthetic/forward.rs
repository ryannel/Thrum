//! Recording of the opaque forward pass: atmosphere, the camera draw and a
//! contribution, and the pipeline choice and bindings Occlusion's depth
//! prepass shares with it.

use super::mesh_arena::MeshId;
use crate::binding;
mod light;
use super::{
    CompiledPass, GpuTimings, GraphColorAttachment, GraphDepthAttachment, OffscreenTarget,
    PreparedSynthetic, Projection, RenderError, SceneContribution, TargetResources,
};
pub(super) use light::{AerialBindings, LightBindings};

/// One layout decision for primary, dry, and mirrored forward draws.
/// The full prepared cloud field stays available to the sky and exposure.
#[derive(Clone, Copy)]
pub(super) struct Weather {
    pub(super) cloud: crate::shaders::CloudVariant,
    pub(super) charts: crate::atmosphere::overlay::ChartBindings,
    pub(super) mapped: binding::StageBindings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CameraDraw {
    Forward,
    Depth,
    AmbientReceiver,
}

pub(super) fn mesh_stage_visibility(features: wgpu::Features) -> wgpu::ShaderStages {
    if features.contains(wgpu::Features::EXPERIMENTAL_MESH_SHADER) {
        wgpu::ShaderStages::TASK | wgpu::ShaderStages::MESH
    } else {
        wgpu::ShaderStages::empty()
    }
}

pub(super) fn view_entries(
    meshes: bool,
    camera_mode: super::CullMode,
    shadow_stages: Option<wgpu::ShaderStages>,
    air_shadow: bool,
) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX
                | wgpu::ShaderStages::FRAGMENT
                | wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(super::VIEW_BYTES as u64),
            },
            count: None,
        },
        binding::uniform(
            1,
            wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
            super::AUX_BYTES as u64,
        ),
    ];
    if meshes {
        entries.push(super::BucketRoute::view_layout_entry(
            super::camera_culling::VISIBLE_BINDING,
        ));
    } else {
        entries.extend(super::camera_culling::view_layout_entry(camera_mode));
    }
    if let Some(stages) = shadow_stages {
        entries.extend([
            binding::uniform(2, stages, super::shadow::SAMPLE_BYTES as u64),
            binding::texture(
                3,
                stages,
                wgpu::TextureSampleType::Depth,
                wgpu::TextureViewDimension::D2Array,
            ),
            binding::sampler(
                super::shadow::FILTER_SAMPLER_BINDING,
                stages,
                wgpu::SamplerBindingType::NonFiltering,
            ),
        ]);
        if air_shadow {
            entries.push(super::air_shadow::VIEW_ENTRY);
        }
    }
    entries
}

impl PreparedSynthetic {
    pub(super) fn draws_dry_material(&self) -> bool {
        self.wetness.as_ref().is_some_and(|field| !field.active())
    }

    pub(super) fn encode_opaque(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        graph_ids: &TargetResources,
        compiled: &CompiledPass,
        timings: Option<&mut GpuTimings>,
        contribution: Option<&dyn SceneContribution>,
        exposure_side: usize,
        observing_depth: bool,
        defer_contribution_to_identity: bool,
    ) -> Result<(), RenderError> {
        let owners = timings.as_ref().map(|_| {
            self.contribution_owners.resolve_fused(
                crate::timing::FusedPassRole::Opaque,
                self.has_synthetic_geometry(),
                self.atmosphere.is_some(),
                contribution.is_some() && !defer_contribution_to_identity,
            )
        });
        let mut pass = self.begin_forward(
            encoder,
            target,
            graph_ids,
            compiled,
            timings,
            owners.as_ref(),
            observing_depth,
        )?;
        target.set_drawn_viewport(&mut pass);
        if let Some(atmosphere) = self.atmosphere.as_ref() {
            atmosphere.draw(&mut pass, exposure_side);
        }
        self.bind_forward(
            &mut pass,
            target,
            &target.view_bind_group,
            exposure_side,
            CameraDraw::Forward,
        )?;
        self.draw_camera(&mut pass, target, CameraDraw::Forward)?;
        if !defer_contribution_to_identity && let Some(contribution) = contribution {
            contribution.draw(&mut pass);
        }
        Ok(())
    }

    /// Four-target continuation pass that loads sky and built-in geometry colour/depth
    /// and clears the `R32Uint` identity target to zero before drawing participating
    /// contributions once in place of their ordinary draw.
    pub(super) fn encode_forward_identity(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        graph_ids: &TargetResources,
        compiled: &CompiledPass,
        timings: Option<&mut GpuTimings>,
        contribution: Option<&dyn SceneContribution>,
        exposure_side: usize,
    ) -> Result<(), RenderError> {
        let mut pass =
            self.begin_forward_identity(encoder, target, graph_ids, compiled, timings)?;
        target.set_drawn_viewport(&mut pass);
        self.bind_forward_groups(&mut pass, target, &target.view_bind_group, exposure_side)?;
        if let Some(contribution) = contribution {
            contribution.draw_with_identity(&mut pass);
        }
        Ok(())
    }

    /// The forward attachments, cleared.
    pub(super) fn begin_forward<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        graph_ids: &TargetResources,
        compiled: &CompiledPass,
        timings: Option<&mut GpuTimings>,
        owners: Option<&crate::timing::PassOwners>,
        observing_depth: bool,
    ) -> Result<wgpu::RenderPass<'e>, RenderError> {
        let colour = [
            Some(GraphColorAttachment {
                resource: &graph_ids.scene,
                range: 0..1,
                view: &target.scene_view,
                clear: self.background,
            }),
            Some(GraphColorAttachment {
                resource: &graph_ids.motion,
                range: 0..1,
                view: &target.motion_view,
                clear: wgpu::Color::TRANSPARENT,
            }),
            Some(GraphColorAttachment {
                resource: &graph_ids.reactive,
                range: 0..1,
                view: &target.reactive_view,
                clear: wgpu::Color::TRANSPARENT,
            }),
        ];
        let depth = Some(GraphDepthAttachment {
            resource: &graph_ids.depth,
            range: 0..1,
            view: target.forward_depth_for(observing_depth),
            clear: 0.0,
            renewed: false,
        });
        let pass = compiled.begin_render_with_owners(
            encoder,
            colour,
            depth,
            self.key.device_generation,
            timings,
            owners,
        )?;
        pass.ok_or(RenderError::GraphPassMismatch)
    }

    /// Four-target continuation: loads scene, motion, reactive and stored depth,
    /// and clears the `R32Uint` identity attachment to zero.
    fn begin_forward_identity<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        graph_ids: &TargetResources,
        compiled: &CompiledPass,
        timings: Option<&mut GpuTimings>,
    ) -> Result<wgpu::RenderPass<'e>, RenderError> {
        let identity_id = graph_ids
            .identity
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let identity_view = target
            .identity_view()
            .ok_or(RenderError::GraphPassMismatch)?;
        let colour = [
            Some(GraphColorAttachment {
                resource: &graph_ids.scene,
                range: 0..1,
                view: &target.scene_view,
                clear: self.background,
            }),
            Some(GraphColorAttachment {
                resource: &graph_ids.motion,
                range: 0..1,
                view: &target.motion_view,
                clear: wgpu::Color::TRANSPARENT,
            }),
            Some(GraphColorAttachment {
                resource: &graph_ids.reactive,
                range: 0..1,
                view: &target.reactive_view,
                clear: wgpu::Color::TRANSPARENT,
            }),
            Some(GraphColorAttachment {
                resource: identity_id,
                range: 0..1,
                view: identity_view,
                clear: wgpu::Color::TRANSPARENT,
            }),
        ];
        let depth = Some(GraphDepthAttachment {
            resource: &graph_ids.depth,
            range: 0..1,
            view: target.forward_depth_for(true),
            clear: 0.0,
            renewed: false,
        });
        let pass =
            compiled.begin_render(encoder, colour, depth, self.key.device_generation, timings)?;
        pass.ok_or(RenderError::GraphPassMismatch)
    }

    /// Bind groups 0, 1, 2 and 3 matching the forward opaque pass.
    fn bind_forward_groups(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: &OffscreenTarget,
        view_group: &wgpu::BindGroup,
        exposure_side: usize,
    ) -> Result<(), RenderError> {
        let view_offset = self.view_stride * u32::from(target.frame_revision & 1 != 0);
        let offsets = [view_offset, 0];
        let bound = if self.bucket_route.is_some() { 2 } else { 1 };
        pass.set_bind_group(0, view_group, &offsets[..bound]);
        self.bind_forward_lighting(pass, target, exposure_side)?;
        pass.set_bind_group(2, &self.materials, &[]);
        pass.set_bind_group(3, self.history.read_group(), &[]);
        Ok(())
    }

    /// Bind the selected camera pipeline and its view, geometry and scene groups.
    pub(super) fn bind_forward(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: &OffscreenTarget,
        view_group: &wgpu::BindGroup,
        exposure_side: usize,
        draw: CameraDraw,
    ) -> Result<(), RenderError> {
        let two_sided = usize::from(self.instance_upload.two_sided_count() != 0);
        let pipeline = match draw {
            CameraDraw::Depth => &self
                .depth_prepass
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?[two_sided],
            CameraDraw::AmbientReceiver => &self
                .ambient_receiver_pipelines
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?[two_sided],
            CameraDraw::Forward if self.draws_dry_material() => &self
                .dry_pipelines
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?[two_sided],
            CameraDraw::Forward if two_sided == 0 => &self.pipeline,
            CameraDraw::Forward => &self.pipeline_two_sided,
        };
        pass.set_pipeline(pipeline);
        let view_offset = self.view_stride * u32::from(target.frame_revision & 1 != 0);
        // The bucket route binds each bucket's segment offset as it draws.
        let offsets = [view_offset, 0];
        let bound = if self.bucket_route.is_some() { 2 } else { 1 };
        pass.set_bind_group(0, view_group, &offsets[..bound]);
        if draw == CameraDraw::Depth {
            pass.set_bind_group(1, &self.light[exposure_side], &[]);
        } else {
            self.bind_forward_lighting(pass, target, exposure_side)?;
        }
        pass.set_bind_group(2, &self.materials, &[]);
        pass.set_bind_group(3, self.history.read_group(), &[]);
        let view = self.pending_view.as_ref().unwrap_or(&self.view_sample);
        // The orthographic diagnostic keeps world XY as clip XY while its
        // camera looks from -Z, so it draws the cube's reversed winding. Both
        // rows share the cube's vertices; only the index range differs.
        let mesh = if matches!(view.projection(), Projection::OrthographicFixture) {
            MeshId::CUBE_REVERSED
        } else {
            MeshId::CUBE
        };
        let row = self
            .mesh_arena
            .row(mesh)
            .ok_or(RenderError::GraphPassMismatch)?;
        let buffers = self
            .mesh_arena
            .buffers()
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_index_buffer(
            buffers.indices.slice(row.index_bytes()),
            wgpu::IndexFormat::Uint32,
        );
        Ok(())
    }

    pub(super) fn bind_forward_lighting(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: &OffscreenTarget,
        exposure_side: usize,
    ) -> Result<(), RenderError> {
        if self.uses_shadow_rays()
            || self.lamp_shadows.is_some()
            || self.ambient.is_some()
            || self.screen_occlusion.is_some()
            || self.probe_volume.is_some()
            || self.screen_reflection.is_some()
        {
            pass.set_bind_group(1, &self.ray_light_group(exposure_side, target)?, &[]);
        } else {
            pass.set_bind_group(1, &self.light[exposure_side], &[]);
        }
        Ok(())
    }
}

impl OffscreenTarget {
    pub(super) fn forward_depth_for(&self, observing_depth: bool) -> &wgpu::TextureView {
        self.day_depth
            .as_ref()
            .filter(|_| !self.draw_stars && !observing_depth)
            .map_or(&self.depth, |(_, view)| view)
    }
}

impl super::SyntheticTargetInputs {
    /// What the scene's view group holds, over a target's own `aux` record. `visible` is the list
    /// of rows that a scene which culls or sorts its meshes draws from.
    pub(super) fn view_entries<'a>(
        &'a self,
        aux: &'a wgpu::Buffer,
        visible: Option<wgpu::BindGroupEntry<'a>>,
    ) -> Vec<wgpu::BindGroupEntry<'a>> {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &self.view_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(super::VIEW_BYTES as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: aux.as_entire_binding(),
            },
        ];
        entries.extend(visible);
        if let Some(sun) = &self.shadow {
            entries.extend([
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sun.samples.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sun.maps.array_view),
                },
                wgpu::BindGroupEntry {
                    binding: super::shadow::FILTER_SAMPLER_BINDING,
                    resource: wgpu::BindingResource::Sampler(&sun.filter_sampler),
                },
            ]);
        }
        entries.extend(
            self.air_shadow
                .as_ref()
                .map(super::AirShadowPrepared::view_entry),
        );
        entries
    }
}
