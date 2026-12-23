//! The renderer's look for the one a game asks for.

use crate::{Contact, Edges, Look};
use thrum_render::{
    capabilities::{
        AmbientOcclusionMethod, AmbientOcclusionRequest, CameraChainRequest, CameraEffects,
        GlobalIlluminationRequest, ReflectionsRequest,
    },
    look::{Look as Drawn, Sampling},
};

impl Look {
    /// The renderer's look for this one: its standard, less what is off.
    pub(crate) fn drawn(self) -> Drawn {
        let standard = Drawn::standard();
        Drawn {
            sampling: match self.edges {
                Edges::Rough => Sampling::Spatial,
                Edges::Smooth => Sampling::Governed,
                Edges::Full => Sampling::Recipe,
            },
            ambient_occlusion: match (self.contact, standard.ambient_occlusion) {
                (Contact::Traced, AmbientOcclusionRequest::Radius { metres, .. }) => {
                    AmbientOcclusionRequest::Radius {
                        metres,
                        preferred: AmbientOcclusionMethod::Traced,
                    }
                }
                (Contact::Off, _) => AmbientOcclusionRequest::Off,
                (_, standard) => standard,
            },
            global_illumination: if self.bounce {
                standard.global_illumination
            } else {
                GlobalIlluminationRequest::Off
            },
            reflections: if self.reflections {
                standard.reflections
            } else {
                ReflectionsRequest::Off
            },
            lamp_shadows: self.lamp_shadows,
            camera_chain: if self.bloom > 0.0 {
                standard.camera_chain
            } else {
                CameraChainRequest::NONE
            }
            .with_eye(),
            camera_effects: CameraEffects {
                bloom_intensity: (standard.camera_effects.bloom_intensity * self.bloom).min(1.0),
            },
            ..standard
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_takes_the_engines_standard_less_what_is_off() {
        assert_eq!(
            Look::standard().drawn(),
            Drawn {
                sampling: Sampling::Governed,
                camera_chain: Drawn::standard().camera_chain.with_eye(),
                ..Drawn::standard()
            }
        );
        let plain = Look::plain().drawn();
        assert!(!plain.builds_up_over_frames());
        assert!(plain.hardware_requests().is_empty());
        assert_eq!(plain.camera_chain, CameraChainRequest::NONE.with_eye());
        // The curve, the eye and the air stay, so turning parts off does not change the light.
        assert_eq!(plain.tone_map, Drawn::standard().tone_map);
        assert_eq!(plain.air, Drawn::standard().air);
    }
}
