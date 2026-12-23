//! Replace a running host's prepared 3D scene between two frames.

use super::{
    CreationPhase, ExtractReport, FrameError, FrameHost, FrameWorld, PreparedRenderer,
    RenderExtractor, SceneApplyReport, SceneSource, ViewDiscontinuity, preparation,
    prepare_interface,
};
use crate::synthetic::SyntheticScene;
use std::sync::Arc;

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Replace the prepared 3D scene and optional interface on the existing device and surface
    /// between two frames, keeping the device, queue, presenter and world. An attached scene
    /// contribution is detached; attach its successor afterwards.
    ///
    /// # Errors
    /// Refuses a 2D host or a GPU preparation failure, leaving the current scene intact.
    pub async fn replace_scene(
        &mut self,
        mut scene: SyntheticScene,
        interface: Option<crate::sprite::InterfaceConfig>,
    ) -> Result<(), FrameError> {
        let PreparedRenderer::ThreeD(current) = &self.prepared else {
            return Err(FrameError::InvalidState(
                "replace_scene requires a 3D scene host",
            ));
        };
        let capabilities = current.capabilities().clone();
        let exposure = current.fallback_exposure();
        let _region = self
            .creations
            .region(CreationPhase::Recovery, "scene-replace");
        let prepared_interface =
            prepare_interface(&capabilities, &self.queue, interface.as_ref()).await?;
        let frame = self.replacement_frame(self.render_extent, self.visual_lighting)?;
        scene.view = frame.view;
        let extent = self.render_extent;
        let queue = self.queue.clone();
        let mut gpu = preparation::prepare_3d_transition(
            scene.ray_admission(&capabilities),
            async |selection| {
                preparation::validate_attempt(&capabilities, selection, async || {
                    preparation::prepare_scene(
                        &capabilities,
                        &queue,
                        &scene,
                        frame.lighting,
                        exposure,
                        extent,
                        self.presenter.is_some(),
                        crate::contribution::ContributionPasses::default(),
                        crate::timing::ContributionOwners::default(),
                        crate::contribution::EffectGraph::default(),
                        None,
                        selection,
                        prepared_interface
                            .as_deref()
                            .map(crate::sprite::interface::PreparedInterface::inputs),
                    )
                    .await
                })
                .await
            },
        )
        .await?;
        gpu.bind_presenter(self.presenter.as_ref())?;
        self.retired_slots
            .extend(std::mem::replace(&mut self.slots, gpu.slots));
        self.prepared = gpu.prepared;
        self.interface = prepared_interface;
        self.contribution = None;
        self.contribution_error = None;
        let capacity = scene.instances.len();
        self.scene = scene;
        self.extractor = RenderExtractor::new(capacity, capacity);
        self.last_extracted = ExtractReport::default();
        self.last_scene_apply = SceneApplyReport::default();
        self.changed_slots = Vec::with_capacity(capacity);
        self.placed_rows = crate::synthetic::picture_rows::PlacedRows::default();
        self.last_view_source = None;
        self.history_reset_pending = ViewDiscontinuity::CameraCut;
        self.upload_reset_pending = true;
        self.visual_owner = Arc::new(());
        self.resize_drawable_capture();
        if let Some(governor) = &mut self.governor {
            governor.refresh();
        }
        Ok(())
    }
}
