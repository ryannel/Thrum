//! Leave one part of the picture out, so that a tool can see what it adds.

use super::{FrameError, FrameHost, FrameWorld, PicturePart, SceneSource};
use crate::{
    capabilities::{
        AmbientOcclusionRequest, CameraEffects, GlobalIlluminationRequest, ReflectionsRequest,
    },
    synthetic::{SyntheticScene, SyntheticView},
};

/// What a scene asked for before a part was left out.
#[derive(Clone, Copy, PartialEq)]
struct Requests {
    sun_shadows: bool,
    lamp_shadows: bool,
    ambient_occlusion: AmbientOcclusionRequest,
    global_illumination: GlobalIlluminationRequest,
    reflections: ReflectionsRequest,
}

impl Requests {
    fn of(scene: &SyntheticScene) -> Self {
        Self {
            sun_shadows: scene.sun_shadows,
            lamp_shadows: scene.lamp_shadows,
            ambient_occlusion: scene.ambient_occlusion,
            global_illumination: scene.global_illumination,
            reflections: scene.reflections,
        }
    }

    fn put(self, scene: &mut SyntheticScene) {
        scene.sun_shadows = self.sun_shadows;
        scene.lamp_shadows = self.lamp_shadows;
        scene.ambient_occlusion = self.ambient_occlusion;
        scene.global_illumination = self.global_illumination;
        scene.reflections = self.reflections;
    }

    const fn without(mut self, part: PicturePart) -> Self {
        match part {
            PicturePart::SunShadows => self.sun_shadows = false,
            PicturePart::ContactShading => self.ambient_occlusion = AmbientOcclusionRequest::Off,
            PicturePart::BouncedLight => self.global_illumination = GlobalIlluminationRequest::Off,
            PicturePart::Reflections => self.reflections = ReflectionsRequest::Off,
            PicturePart::LampShadows => self.lamp_shadows = false,
            // The view carries it, so nothing is prepared again.
            PicturePart::Bloom => {}
        }
        self
    }
}

/// The part now missing, and the requests to put back.
#[derive(Clone, Copy)]
pub(super) struct LeftOut {
    part: PicturePart,
    requests: Requests,
}

impl LeftOut {
    pub(super) fn dress(self, view: SyntheticView) -> Result<SyntheticView, FrameError> {
        if self.part == PicturePart::Bloom {
            view.with_camera_effects(CameraEffects::default())
                .map_err(FrameError::Render)
        } else {
            Ok(view)
        }
    }
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Draw the scene without `part` from the next frame, or whole again with `None`. The world,
    /// its clock, the camera and the scene's content stay. The scene is prepared again, as its look
    /// would ask for it, so its frame histories start over, a contribution's among them, and a
    /// picture needs its usual frames to settle.
    ///
    /// # Errors
    /// Refuses a 2D scene, pending frames and a preparation failure, which leaves the picture as it
    /// was.
    pub fn leave_out(&mut self, part: Option<PicturePart>) -> Result<(), FrameError> {
        if self.prepared.three_d().is_none() {
            return Err(FrameError::InvalidState(
                "only a 3D scene has parts to leave out",
            ));
        }
        self.require_ready()?;
        if self.pending_frames() != 0 {
            return Err(FrameError::InvalidState(
                "a part is left out between frames; let the submitted ones complete",
            ));
        }
        let whole = self
            .left_out
            .map_or_else(|| Requests::of(&self.scene), |left| left.requests);
        let current = Requests::of(&self.scene);
        let next = part.map_or(whole, |part| whole.without(part));
        next.put(&mut self.scene);
        // Bloom alone changes no request, and neither does putting it back.
        if current != next
            && let Err(error) = self.prepare_scene_again()
        {
            current.put(&mut self.scene);
            return Err(error);
        }
        self.left_out = part.map(|part| LeftOut {
            part,
            requests: whole,
        });
        Ok(())
    }

    fn prepare_scene_again(&mut self) -> Result<(), FrameError> {
        let _region = self
            .creations
            .region(super::CreationPhase::Transition, "leave-out");
        let mut contribution = self.contribution.take();
        let staged = self.stage_scene_again(contribution.as_deref_mut());
        self.contribution = contribution;
        let staged = staged?;
        self.commit_scene_again(staged);
        Ok(())
    }
}
