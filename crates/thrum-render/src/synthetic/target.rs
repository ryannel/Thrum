//! Target preparation and late surface rebinding; no frame recording.
use super::{
    GraphTextures, OffscreenTarget, PreToneViews, PreparedPreToneInput, PreparedSynthetic,
    RenderError, TargetResources, temporal,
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
        let picture = compiled.ids.pre_tone_view(
            &self.scene_view,
            &self.temporal,
            self.native.as_deref(),
            self.taau.as_ref(),
        )?;
        self.bloom =
            prepared.prepare_bloom_target(&self.device, &self.textures, &compiled.ids, picture)?;
        self.eye = prepared.prepare_eye_target(&self.device, picture);
        self.display = prepared.prepare_target_display(
            &self.device,
            &compiled.ids,
            picture,
            &self.motion_view,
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
impl TargetResources {
    /// The image that is the picture before its glow and its tone, whichever pass finishes it.
    pub(super) fn pre_tone_view<'a>(
        &self,
        scene: &'a wgpu::TextureView,
        temporal: &'a temporal::TemporalTarget,
        native: Option<&'a crate::apple_tile::NativeBinding>,
        taau: Option<&'a super::taau::TaauTarget>,
    ) -> Result<&'a wgpu::TextureView, RenderError> {
        Ok(
            if self.temporal.witness.as_ref() == Some(&self.pre_tone.colour) {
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
        )
    }
}

impl super::SyntheticTargetInputs {
    pub(super) fn prepare_bloom_target(
        &self,
        device: &wgpu::Device,
        textures: &GraphTextures,
        ids: &TargetResources,
        picture: &wgpu::TextureView,
    ) -> Result<Option<super::camera_bloom::BloomTarget>, RenderError> {
        match (&self.bloom, &ids.bloom) {
            (Some(pipelines), Some(resources)) => {
                let active_view = self.pending_view.unwrap_or(self.view_sample);
                Ok(Some(super::camera_bloom::BloomTarget::new(
                    device,
                    pipelines,
                    textures,
                    resources,
                    picture,
                    active_view.camera_effects().bloom_intensity,
                )?))
            }
            (None, None) => Ok(None),
            _ => Err(RenderError::GraphPassMismatch),
        }
    }

    /// Bind the eye to the picture.
    pub(super) fn prepare_eye_target(
        &self,
        device: &wgpu::Device,
        picture: &wgpu::TextureView,
    ) -> Option<super::camera_eye::EyeTarget> {
        self.eye.as_ref().map(|eye| {
            super::camera_eye::EyeTarget::new(device, eye, picture, &self.exposure_samples)
        })
    }

    pub(super) fn prepare_target_display(
        &self,
        device: &wgpu::Device,
        ids: &TargetResources,
        picture: &wgpu::TextureView,
        motion: &wgpu::TextureView,
        bloom: Option<&super::camera_bloom::BloomTarget>,
    ) -> Result<PreparedPreToneInput, RenderError> {
        self.display.prepare_input(
            device,
            ids.pre_tone.clone(),
            PreToneViews {
                colour: picture,
                motion,
                exposure: &self.exposure_samples,
                glow: bloom.map(super::camera_bloom::BloomTarget::glow),
            },
        )
    }

    pub(super) fn prepare_target_volume(&self, device: &wgpu::Device) -> Option<wgpu::BindGroup> {
        self.atmosphere.as_ref()?.prepare_volume_scene_group(
            device,
            self.shadow
                .as_ref()
                .map(|sun| (&sun.samples, &sun.maps.array_view)),
            self.cloud.as_ref(),
        )
    }
}
