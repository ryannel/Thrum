//! Target preparation and late surface rebinding; no frame recording.
use super::{
    AirShadowTarget, GraphTextures, OffscreenTarget, PreToneViews, PreparedPreToneInput,
    PreparedSynthetic, RenderError, ShadowTarget, TargetResources, temporal,
};
impl OffscreenTarget {
    pub(crate) fn bind_surface_graph(
        &mut self,
        prepared: &PreparedSynthetic,
        profile: crate::present::SurfaceProfile,
    ) -> Result<(), RenderError> {
        self.bind_surface_graph_with_inputs(&prepared.target_inputs(), profile)
    }

    pub(crate) fn bind_surface_graph_with_inputs(
        &mut self,
        prepared: &super::SyntheticTargetInputs,
        profile: crate::present::SurfaceProfile,
    ) -> Result<(), RenderError> {
        let compiled =
            prepared.compile_graph(self.width, self.height, self.capture_source, Some(profile))?;
        if self.capture_layout != compiled.capture_layout {
            return Err(RenderError::GraphPassMismatch);
        }
        self.textures
            .rebind(
                self.night_graphs
                    .as_ref()
                    .unwrap_or(&self.day_graphs)
                    .readback
                    .plan(),
                &compiled.night.as_ref().unwrap_or(&compiled.day).readback,
            )
            .map_err(RenderError::Graph)?;
        self.bloom = prepared.prepare_bloom_target(
            &self.device,
            &self.textures,
            &compiled.ids,
            &self.scene_view,
            &self.temporal,
            self.native.as_deref(),
            self.taau.as_ref(),
        )?;
        self.eye = prepared.prepare_eye_target(
            &self.device,
            [
                self.bloom
                    .as_ref()
                    .map(super::camera_bloom::BloomTarget::input_view),
                self.native
                    .as_deref()
                    .map(crate::apple_tile::NativeBinding::output_view),
                self.taau.as_ref().map(|taau| &taau.output),
            ],
            &self.scene_view,
        );
        self.display = prepared.prepare_target_display(
            &self.device,
            &compiled.ids,
            &self.scene_view,
            &self.motion_view,
            &self.temporal,
            self.native.as_deref(),
            self.taau.as_ref(),
            self.bloom.as_ref(),
        )?;
        self.ids = compiled.ids;
        self.day_graphs = compiled.day.bind(prepared)?;
        self.night_graphs = compiled
            .night
            .map(|graphs| graphs.bind(prepared))
            .transpose()?;
        if let Some(observation) = &mut self.observation {
            if observation.depth.is_some() {
                let compiled = prepared.compile_graph_with_observation(
                    self.width,
                    self.height,
                    self.capture_source,
                    Some(profile),
                    super::ForwardObservationMode::Depth,
                )?;
                observation.depth = Some(super::ObservationVariant {
                    day_graphs: compiled.day.bind(prepared)?,
                    night_graphs: compiled
                        .night
                        .map(|graphs| graphs.bind(prepared))
                        .transpose()?,
                    ids: compiled.ids,
                });
            }
            if observation.identity.is_some() {
                let compiled = prepared.compile_graph_with_observation(
                    self.width,
                    self.height,
                    self.capture_source,
                    Some(profile),
                    super::ForwardObservationMode::DepthAndIdentity,
                )?;
                observation.identity = Some(super::ObservationVariant {
                    day_graphs: compiled.day.bind(prepared)?,
                    night_graphs: compiled
                        .night
                        .map(|graphs| graphs.bind(prepared))
                        .transpose()?,
                    ids: compiled.ids,
                });
            }
        }
        Ok(())
    }
}
impl super::SyntheticTargetInputs {
    #[expect(
        clippy::too_many_arguments,
        reason = "pre-tone input selects among the target's active colour producers"
    )]
    pub(super) fn prepare_bloom_target(
        &self,
        device: &wgpu::Device,
        textures: &GraphTextures,
        ids: &TargetResources,
        scene: &wgpu::TextureView,
        temporal: &temporal::TemporalTarget,
        native: Option<&crate::apple_tile::NativeBinding>,
        taau: Option<&super::taau::TaauTarget>,
    ) -> Result<Option<super::camera_bloom::BloomTarget>, RenderError> {
        match (&self.bloom, &ids.bloom) {
            (Some(pipelines), Some(resources)) => {
                let active_view = self.pending_view.unwrap_or(self.view_sample);
                let input_view = if active_view.temporal_diagnostic() {
                    &temporal
                        .witness
                        .as_ref()
                        .ok_or(RenderError::GraphPassMismatch)?
                        .0
                } else if let Some(native) = native {
                    native.output_view()
                } else if let Some(taau) = taau {
                    &taau.output
                } else {
                    scene
                };
                Ok(Some(super::camera_bloom::BloomTarget::new(
                    device,
                    pipelines,
                    textures,
                    resources,
                    input_view,
                    active_view.camera_effects().bloom_intensity,
                )?))
            }
            (None, None) => Ok(None),
            _ => Err(RenderError::GraphPassMismatch),
        }
    }

    /// Bind the eye to the picture: the first of `producers` that this target has, or the scene.
    pub(super) fn prepare_eye_target(
        &self,
        device: &wgpu::Device,
        producers: [Option<&wgpu::TextureView>; 3],
        scene: &wgpu::TextureView,
    ) -> Option<super::camera_eye::EyeTarget> {
        let picture = producers.into_iter().flatten().next().unwrap_or(scene);
        self.eye.as_ref().map(|eye| {
            super::camera_eye::EyeTarget::new(device, eye, picture, &self.exposure_samples)
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "pre-tone input selects among the target's active colour producers"
    )]
    pub(super) fn prepare_target_display(
        &self,
        device: &wgpu::Device,
        ids: &TargetResources,
        scene: &wgpu::TextureView,
        motion: &wgpu::TextureView,
        temporal: &temporal::TemporalTarget,
        native: Option<&crate::apple_tile::NativeBinding>,
        taau: Option<&super::taau::TaauTarget>,
        bloom: Option<&super::camera_bloom::BloomTarget>,
    ) -> Result<PreparedPreToneInput, RenderError> {
        self.display.prepare_input(
            device,
            ids.pre_tone.clone(),
            PreToneViews {
                colour: if let Some(bloom) = bloom {
                    bloom.output_view()
                } else if ids.temporal.witness.as_ref() == Some(&ids.pre_tone.colour) {
                    &temporal
                        .witness
                        .as_ref()
                        .ok_or(RenderError::GraphPassMismatch)?
                        .0
                } else if let Some(native) = native {
                    native.output_view()
                } else if let Some(taau) = taau {
                    &taau.output
                } else {
                    scene
                },
                motion,
                exposure: &self.exposure_samples,
            },
        )
    }

    pub(super) fn prepare_target_shadows(
        &self,
        device: &wgpu::Device,
        textures: &GraphTextures,
        ids: &TargetResources,
    ) -> Result<(Option<ShadowTarget>, Option<AirShadowTarget>), RenderError> {
        let shadow = match (&self.shadow, &ids.shadow) {
            (Some(_prepared_shadow), Some(id)) => Some(ShadowTarget::new(
                textures.texture(id).ok_or(RenderError::GraphPassMismatch)?,
            )),
            (None, None) => None,
            _ => return Err(RenderError::GraphPassMismatch),
        };
        let air_shadow = match (&self.air_shadow, &ids.air_shadow) {
            (Some(air), Some(id)) => Some(
                air.target(
                    device,
                    textures.texture(id).ok_or(RenderError::GraphPassMismatch)?,
                    self.shadow
                        .as_ref()
                        .map(|(samples, _)| samples)
                        .zip(shadow.as_ref()),
                    &self.directional_buffer,
                )?,
            ),
            (None, None) => None,
            _ => return Err(RenderError::GraphPassMismatch),
        };

        Ok((shadow, air_shadow))
    }

    pub(super) fn prepare_target_volume(
        &self,
        device: &wgpu::Device,
        shadow: Option<&ShadowTarget>,
    ) -> Option<wgpu::BindGroup> {
        self.atmosphere.as_ref()?.prepare_volume_scene_group(
            device,
            self.shadow
                .as_ref()
                .map(|(samples, _)| samples)
                .zip(shadow.map(|target| &target.array_view)),
            self.cloud.as_ref(),
        )
    }
}
