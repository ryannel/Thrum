//! Retained inputs for allocating another target ring on the same device.

use crate::capabilities::LampShadowMethod;

use super::{
    AirShadowPrepared, Arc, AtmospherePrepared, BucketRoute, CasterCulling, CloudPrepared,
    ContributionPasses, CullMode, DeviceCapabilities, DirectionalLight, OffscreenTarget,
    PipelineKey, PreparedSynthetic, SdrToneStage, StarPrepared, SyntheticView, TextureClasses,
    Vec3, VisibilityPrepared, camera_culling::CountedSun, mesh_arena, mesh_route,
    packed_light_direction, secondary, shadow, taau, temporal,
};

/// Device resources retain their original handles. Only extent-dependent
/// attachments, bindings and providers are allocated by a target build.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent scene features are copied from the active renderer"
)]
pub(crate) struct SyntheticTargetInputs {
    pub(super) capabilities: DeviceCapabilities,
    pub(super) key: PipelineKey,
    pub(super) owner: Arc<()>,
    pub(super) native: Option<Arc<dyn crate::apple_tile::NativeProvider>>,
    pub(super) temporal_inputs: bool,
    pub(super) temporal: temporal::TemporalInputs,
    pub(super) taau: Option<taau::Taau>,
    pub(super) cloud: Option<CloudPrepared>,
    pub(super) sun_path: bool,
    pub(super) classes: TextureClasses,
    pub(super) row_base_colour_slots: usize,
    pub(super) mesh_buffers: mesh_arena::ArenaBuffers,
    pub(super) ray_demand: bool,
    pub(super) ray_structure: bool,
    pub(super) ray_tree: bool,
    pub(super) ray_hit_radiance: bool,
    pub(super) probe_volume: bool,
    pub(super) traced_view: bool,
    pub(super) traced_reflection_view: bool,
    pub(super) uses_shadow_rays: bool,
    pub(super) lamp_maps: Option<LampShadowMethod>,
    pub(super) screen_occlusion: Option<super::screen_occlusion::Pipelines>,
    pub(super) bloom: Option<super::camera_bloom::BloomPipelines>,
    pub(super) eye: Option<super::camera_eye::EyePipelines>,
    pub(super) screen_reflection: Option<super::screen_reflection::Pipelines>,
    pub(super) ambient: Option<super::raytrace::ambient::Pipelines>,
    pub(super) soft_sun: Option<super::raytrace::soft::SoftPipelines>,
    pub(super) bucket_route: Option<mesh_route::TargetMembers>,
    pub(super) caster_culling: Option<CasterCulling>,
    pub(super) display: SdrToneStage,
    pub(super) interface_inputs: Option<crate::sprite::interface::SpriteInputs>,
    pub(super) view_layout: wgpu::BindGroupLayout,
    pub(super) view_buffer: wgpu::Buffer,
    pub(super) view_sample: SyntheticView,
    pub(super) pending_view: Option<SyntheticView>,
    pub(super) frame_revision: u64,
    pub(super) directional_buffer: wgpu::Buffer,
    pub(super) environment_light: wgpu::Buffer,
    pub(super) cluster_bounds_bytes: Option<u64>,
    pub(super) exposure_samples: [wgpu::Buffer; 2],
    pub(super) instance_buffer: wgpu::Buffer,
    pub(super) history_serials: wgpu::Buffer,
    pub(super) material_bytes: u64,
    pub(super) instance_bytes: u64,
    pub(super) instance_count: u32,
    pub(super) local_light_bytes: u64,
    pub(super) cluster_head_bytes: u64,
    pub(super) cluster_index_bytes: u64,
    pub(super) shadow: Option<TargetSun>,
    pub(super) sun_cascade_count: u32,
    pub(super) sun_outline_count: u32,
    pub(super) refracted_sun: bool,
    pub(super) air_shadow: Option<AirShadowPrepared>,
    pub(super) atmosphere: Option<AtmospherePrepared>,
    pub(super) contribution_passes: ContributionPasses,
    pub(crate) effect_graph: crate::contribution::EffectGraph,
    pub(super) visibility: Option<VisibilityPrepared>,
    pub(super) stars: Option<StarPrepared>,
    pub(super) secondary: Vec<secondary::SecondaryPrepared>,
}

/// What a frame target binds to look the Sun's shadow up.
pub(super) struct TargetSun {
    pub(super) samples: wgpu::Buffer,
    pub(super) filter_sampler: wgpu::Sampler,
    pub(super) maps: shadow::ShadowTarget,
}

impl SyntheticTargetInputs {
    /// Rebuild pictures that are always drawn at their output's size.
    pub(crate) fn always_whole(&mut self) {
        if let Some(provider) = self
            .native
            .as_ref()
            .and_then(|native| native.for_whole_pictures())
        {
            self.native = Some(provider);
        }
    }
}

impl PreparedSynthetic {
    pub(crate) fn target_inputs(&self) -> SyntheticTargetInputs {
        SyntheticTargetInputs {
            capabilities: self.capabilities.clone(),
            key: self.key,
            owner: Arc::clone(&self.owner),
            native: self.native.clone(),
            temporal_inputs: self.temporal_inputs,
            temporal: self.temporal.clone(),
            taau: self.taau.clone(),
            cloud: self.cloud.clone(),
            sun_path: self.sun_path.is_some(),
            classes: self.classes.clone(),
            row_base_colour_slots: self
                .row_materials
                .as_ref()
                .map_or(0, super::mesh_rows::material::RowMaterials::import_count),
            mesh_buffers: self.mesh_arena.buffers().expect("prepared arena").clone(),
            ray_demand: self.mesh_arena.ray_demand(),
            ray_structure: self.ray_structure.is_some(),
            ray_tree: self.ray_tree.is_some(),
            ray_hit_radiance: self.hit_radiance.is_some(),
            probe_volume: self.probe_volume.is_some(),
            traced_view: self.traced_view.is_some(),
            traced_reflection_view: self.traced_reflection_view.is_some(),
            uses_shadow_rays: self.uses_shadow_rays(),
            lamp_maps: self.shadow_selection.lamps,
            screen_occlusion: self
                .screen_occlusion
                .as_ref()
                .map(|screen| screen.pipelines.clone()),
            bloom: self.bloom.clone(),
            eye: self.eye.clone(),
            screen_reflection: self
                .screen_reflection
                .as_ref()
                .map(|screen| screen.pipelines.clone()),
            ambient: self
                .ambient
                .as_ref()
                .map(|ambient| ambient.pipelines.clone()),
            soft_sun: self.soft_sun.as_ref().map(|soft| soft.pipelines.clone()),
            bucket_route: self.bucket_route.as_ref().map(BucketRoute::target_members),
            caster_culling: self
                .caster_culling
                .as_ref()
                .map(|(culling, _)| culling.clone()),
            display: self.display.clone(),
            interface_inputs: self.interface_inputs.clone(),
            view_layout: (*self.view_layout).clone(),
            view_buffer: self.view_buffer.clone(),
            view_sample: self.view_sample,
            pending_view: self.pending_view,
            frame_revision: self.frame_revision,
            directional_buffer: self.directional_buffer.clone(),
            environment_light: self.environment_light.clone(),
            cluster_bounds_bytes: self
                .cluster_compute
                .as_ref()
                .map(|compute| compute.bounds.size()),
            exposure_samples: self.exposure.samples.clone(),
            instance_buffer: self.instance_upload.buffer().clone(),
            history_serials: self.history.serial_buffer().clone(),
            material_bytes: self.material_bytes,
            instance_bytes: self.instance_bytes,
            instance_count: self.instance_count,
            local_light_bytes: self.local_light_bytes,
            cluster_head_bytes: self.cluster_head_bytes,
            cluster_index_bytes: self.cluster_index_bytes,
            shadow: self.shadow.as_ref().map(|shadow| TargetSun {
                samples: shadow.sample_buffer.clone(),
                filter_sampler: shadow.filter_sampler.clone(),
                maps: shadow.maps().clone(),
            }),
            sun_cascade_count: self.shadow_cascade_count(),
            sun_outline_count: self.shadow_outline_count(),
            refracted_sun: self
                .shadow
                .as_ref()
                .is_some_and(super::ShadowPrepared::has_refracted_view),
            air_shadow: self.air_shadow.clone(),
            atmosphere: self.atmosphere.clone(),
            contribution_passes: self.contribution_passes,
            effect_graph: self.effect_graph.clone(),
            visibility: self.visibility.clone(),
            stars: self.stars.clone(),
            secondary: self.secondary.clone(),
        }
    }

    pub(super) fn update_auxiliary_history(
        &mut self,
        queue: &wgpu::Queue,
        target: &OffscreenTarget,
        view: &SyntheticView,
        drawn: [u32; 2],
        output: [u32; 2],
        light_data: &DirectionalLight,
    ) {
        let history_valid = self.history.candidate_identity(view.history_reset())[1] != 0;
        if let Some(taau) = &target.taau {
            taau.update(
                queue,
                [view, &self.view_sample],
                history_valid,
                self.lamps_jumped,
                drawn,
                output,
            );
        }
        if let Some((soft, target)) = self.soft_sun.as_mut().zip(target.soft_sun.as_ref()) {
            soft.update(
                queue,
                target,
                (view, &self.view_sample),
                drawn,
                history_valid,
                packed_light_direction(light_data),
            );
        }
        if let Some((ambient, target)) = self.ambient.as_mut().zip(target.ambient.as_ref()) {
            ambient.update(
                queue,
                target,
                (view, &self.view_sample),
                drawn,
                history_valid,
            );
        }
        if let Some((screen, target)) = self
            .screen_occlusion
            .as_mut()
            .zip(target.screen_occlusion.as_ref())
        {
            screen.update(
                queue,
                target,
                (view, &self.view_sample),
                drawn,
                history_valid,
            );
        }
        if let Some((reflections, target)) = self
            .screen_reflection
            .as_mut()
            .zip(target.screen_reflection.as_ref())
        {
            reflections.update(
                queue,
                target,
                (view, &self.view_sample),
                drawn,
                history_valid,
            );
        }
        if let Some(probes) = self.probe_volume.as_mut() {
            probes.update(
                queue,
                Vec3::from(view.camera_position()),
                view.camera_cut(),
                (
                    Vec3::from_slice(&light_data.direction_to_light[..3]),
                    Vec3::from_slice(&light_data.irradiance[..3]),
                    self.atmosphere
                        .as_ref()
                        .map_or([0.0; 2], AtmospherePrepared::overlay_state)
                        .into(),
                ),
            );
        }
    }

    /// Advance retained camera, transform and exposure sides after successful submission.
    pub fn commit_frame(&mut self) {
        if let Some(atmosphere) = self.atmosphere.as_mut() {
            atmosphere.commit();
        }
        if let Some(shadow) = &self.shadow {
            shadow.kept().submitted();
        }
        if let Some(view) = self.pending_view.take() {
            self.view_sample = view;
            self.jitter_phase = (self.phase_of(&view) + 1) % super::view::JITTER_FRAMES;
            self.history.submitted();
            if let Some(soft) = self.soft_sun.as_mut() {
                soft.submitted();
            }
            if let Some(ambient) = &mut self.ambient {
                ambient.submitted();
            }
            if let Some(screen) = &mut self.screen_occlusion {
                screen.submitted();
            }
            if let Some(reflections) = &mut self.screen_reflection {
                reflections.submitted();
            }
            if let Some(probes) = &mut self.probe_volume {
                probes.submitted();
            }
        }
    }

    /// Have a detached capture read the light that the probes hold, and leave it for the picture after
    /// it. `cut` says that they may hold another place's.
    pub(crate) fn hold_probes(&mut self, cut: bool) {
        if let Some(probes) = &mut self.probe_volume {
            probes.hold(cut);
        }
    }

    /// Draw the Sun's maps whole in the next picture.
    pub(crate) fn forget_sun_maps(&self) {
        if let Some(shadow) = &self.shadow {
            shadow.kept().forget();
        }
    }

    /// Reset temporal correspondence when the authoritative world or replay
    /// timeline changes. A later submitted view establishes fresh history.
    pub fn synchronize_history(&mut self, queue: &wgpu::Queue, epoch: u128, timeline: u64) {
        let source = (epoch, timeline);
        if self.history_source != Some(source) {
            self.history.reset(queue);
            self.forget_sun_maps();
            if let Some(probes) = &mut self.probe_volume {
                probes.invalidate();
            }
            self.history_source = Some(source);
        }
    }
}

impl SyntheticTargetInputs {
    /// The caster lists whose counts are read back: every cascade's, and the height map's.
    pub(super) fn counted_suns(&self) -> Vec<CountedSun> {
        if self.caster_culling.is_none() || self.visibility.is_none() {
            return Vec::new();
        }
        let outlined = |cascade: u32| cascade < self.sun_outline_count;
        (0..self.sun_cascade_count)
            .map(|cascade| CountedSun {
                list: cascade as usize,
                layers: if outlined(cascade) {
                    crate::shader_constants::SUN_OUTLINE_SAMPLES
                } else {
                    1
                },
            })
            .chain(std::iter::once(CountedSun {
                list: shadow::HEIGHT_LAYER,
                layers: 1,
            }))
            .collect()
    }

    pub(super) fn camera_culling(&self) -> CullMode {
        self.visibility
            .as_ref()
            .map_or(CullMode::Direct, VisibilityPrepared::mode)
    }
}
