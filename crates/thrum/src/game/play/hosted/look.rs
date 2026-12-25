//! The renderer's look for the one a game asks for.

use crate::{Contact, Edges, GivesWay, Look};
use thrum_render::{
    capabilities::{
        AmbientOcclusionMethod, AmbientOcclusionRequest, CameraChainRequest, CameraEffects,
        GlobalIlluminationRequest, ReflectionsRequest,
    },
    governor::{GivesWay as Part, Order},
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
            gives_way: order(self.gives_way.into_iter().flatten()),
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

/// The renderer's order for the one a game asks for.
fn order(parts: impl Iterator<Item = GivesWay>) -> Order {
    let parts: Vec<_> = parts
        .map(|part| match part {
            GivesWay::Size => Part::Size,
            GivesWay::Outdoors => Part::Effects,
            GivesWay::Water => Part::Water,
            GivesWay::Air => Part::Air,
            GivesWay::LampShadows => Part::LampShadows,
            GivesWay::BouncedLight => Part::BouncedLight,
            GivesWay::Contact => Part::Contact,
            GivesWay::Particles => Part::Particles,
            GivesWay::Reflections => Part::Reflections,
        })
        .collect();
    Order::new(&parts)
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
                // The engine's own order, with the clouds nearer the front.
                gives_way: Order::new(&[
                    Part::Size,
                    Part::Effects,
                    Part::Water,
                    Part::Air,
                    Part::LampShadows,
                    Part::BouncedLight,
                    Part::Contact,
                    Part::Particles,
                    Part::Reflections,
                ]),
                camera_chain: Drawn::standard().camera_chain.with_eye(),
                ..Drawn::standard()
            }
        );
        let maze =
            Look::standard().gives_way(&[GivesWay::Contact, GivesWay::Size, GivesWay::Contact]);
        assert!(
            maze.drawn()
                .gives_way
                .parts()
                .eq([Part::Contact, Part::Size])
        );
        let plain = Look::plain().drawn();
        assert!(!plain.builds_up_over_frames());
        assert_eq!(plain.hardware_requests(), []);
        assert_eq!(plain.camera_chain, CameraChainRequest::NONE.with_eye());
        // The curve, the eye and the air stay, so turning parts off does not change the light.
        assert_eq!(plain.tone_map, Drawn::standard().tone_map);
        assert_eq!(plain.air, Drawn::standard().air);
    }
}
