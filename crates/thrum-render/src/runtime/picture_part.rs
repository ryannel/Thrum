//! The parts of a 3D picture that a tool can ask about one at a time.

use super::{FrameHost, FrameWorld, SceneSource};
use crate::capabilities::{AmbientOcclusionRequest, GlobalIlluminationRequest, ReflectionsRequest};

/// A part of a 3D picture that can be left out of a running scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PicturePart {
    /// Shadows of the Sun.
    SunShadows,
    /// Darkening where surfaces meet.
    ContactShading,
    /// Light bounced from lit surfaces.
    BouncedLight,
    /// Reflections of what the camera sees.
    Reflections,
    /// Shadows of local lights.
    LampShadows,
    /// Glow around bright pixels.
    Bloom,
}

impl PicturePart {
    /// Every part, in the order a tool reports them.
    pub const ALL: [Self; 6] = [
        Self::SunShadows,
        Self::ContactShading,
        Self::BouncedLight,
        Self::Reflections,
        Self::LampShadows,
        Self::Bloom,
    ];

    /// The part's plain name, as [`crate::look::LookPart`] writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SunShadows => "Sun shadows",
            Self::ContactShading => "contact shading",
            Self::BouncedLight => "bounced light",
            Self::Reflections => "reflections",
            Self::LampShadows => "lamp shadows",
            Self::Bloom => "bloom",
        }
    }
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Whether the running scene draws `part`, or why it does not.
    ///
    /// # Errors
    /// Returns the reason in words.
    pub fn draws_part(&self, part: PicturePart) -> Result<(), &'static str> {
        if self.prepared.three_d().is_none() {
            return Err("a 2D scene has no such part");
        }
        let (asked, drawn) = match part {
            PicturePart::SunShadows => (self.scene.sun_shadows, true),
            PicturePart::ContactShading => (
                self.scene.ambient_occlusion != AmbientOcclusionRequest::Off,
                self.ambient_occlusion_selection().method.is_some(),
            ),
            PicturePart::BouncedLight => (
                self.scene.global_illumination != GlobalIlluminationRequest::Off,
                self.global_illumination_selection().method.is_some(),
            ),
            PicturePart::Reflections => (
                self.scene.reflections != ReflectionsRequest::Off,
                self.reflections_selection().method.is_some(),
            ),
            PicturePart::LampShadows => (
                self.scene.lamp_shadows,
                self.shadow_selection().lamps.is_some(),
            ),
            PicturePart::Bloom => (self.camera_chain_selection().bloom, true),
        };
        match (asked, drawn) {
            (true, true) => Ok(()),
            (true, false) => Err("the scene asks for it and this device cannot draw it"),
            (false, _) => Err("the scene does not ask for it"),
        }
    }

    /// Why no pixel of this scene can be traced back to the object that drew it.
    #[must_use]
    pub fn identity_refusal(&self) -> &'static str {
        if self.prepared.three_d().is_none() {
            "a 2D scene keeps no identity for its pixels"
        } else if self
            .contribution
            .as_ref()
            .is_some_and(|contribution| !contribution.supports_forward_identity())
        {
            "what this scene adds to the picture, such as its cooked models, does not write which \
             object drew a pixel"
        } else {
            "the frame does not keep which object drew a pixel"
        }
    }
}
