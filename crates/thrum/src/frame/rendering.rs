//! How a 3D game's scenes are drawn, beyond what is in them.
use crate::Light3d;

/// How a 3D game is drawn: its edges, its shade and what light does after it lands.
///
/// A 3D game has [`Look::standard`] with nothing set. Name a look with
/// [`Game::look`](crate::Game::look) to turn a part off or up. Each device draws what it can: the
/// `status` tool of `thrum mcp` says what was asked for, what was chosen and why.
///
/// Every part together costs about 10 to 16 milliseconds of an M3 Max's graphics time for each
/// picture at 1920 by 1080, and [`Look::plain`] 4 to 6. Each part below says its share of that.
///
/// ```
/// use thrum::prelude::*;
/// use thrum::Contact;
/// let look = Look::standard().reflections(false).contact(Contact::Traced);
/// let _game = Game::new("Yard").scene(|_: &mut Scene| {}).look(look);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub(crate) edges: Edges,
    pub(crate) contact: Contact,
    pub(crate) bounce: bool,
    pub(crate) reflections: bool,
    pub(crate) lamp_shadows: bool,
    pub(crate) lamps: u32,
    pub(crate) bloom: f32,
    pub(crate) exposure: f32,
}

/// How a [`Look`] draws edges and fine detail.
///
/// ```
/// let _still = thrum::Look::standard().edges(thrum::Edges::Full);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Edges {
    /// One sample a pixel: jagged edges, and nothing carried from one picture to the next.
    ///
    /// ```
    /// let _pixels = thrum::Look::standard().edges(thrum::Edges::Rough);
    /// ```
    Rough,
    /// Smooth edges, rebuilt from several pictures. On a Mac the picture is drawn smaller than the
    /// window when it must be, to hold the display's rate.
    ///
    /// ```
    /// assert_eq!(thrum::Edges::default(), thrum::Edges::Smooth);
    /// ```
    #[default]
    Smooth,
    /// Smooth edges, always drawn at the window's own size.
    ///
    /// ```
    /// let _sharp = thrum::Look::standard().edges(thrum::Edges::Full);
    /// ```
    Full,
}

/// How a [`Look`] darkens the places light cannot reach: corners, seams and the ground under a
/// thing that stands on it.
///
/// ```
/// let _traced = thrum::Look::standard().contact(thrum::Contact::Traced);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Contact {
    /// None. Things seem to float a little.
    ///
    /// ```
    /// let _flat = thrum::Look::standard().contact(thrum::Contact::Off);
    /// ```
    Off,
    /// From what the camera sees.
    ///
    /// ```
    /// assert_eq!(thrum::Contact::default(), thrum::Contact::Screen);
    /// ```
    #[default]
    Screen,
    /// By rays, which also find what is out of the picture. A device without rays uses
    /// [`Screen`](Self::Screen).
    ///
    /// ```
    /// let _exact = thrum::Look::standard().contact(thrum::Contact::Traced);
    /// ```
    Traced,
}

impl Default for Look {
    fn default() -> Self {
        Self::standard()
    }
}

impl Look {
    /// Everything on: smooth edges, contact shading, bounced light, reflections, lamps that cast
    /// shadows and a gentle bloom.
    ///
    /// ```
    /// assert_eq!(thrum::Look::standard(), thrum::Look::default());
    /// ```
    pub const fn standard() -> Self {
        Self {
            edges: Edges::Smooth,
            contact: Contact::Screen,
            bounce: true,
            reflections: true,
            lamp_shadows: true,
            lamps: Light3d::MOST,
            bloom: 1.0,
            exposure: 0.0,
        }
    }

    /// The Sun, its shadows, the sky's light and the lamps, with every other part off. It is the
    /// cheapest look, for a game that wants flat, hard-edged pictures.
    ///
    /// ```
    /// use thrum::{Edges, Look};
    /// let _toy = Look::plain().edges(Edges::Smooth);
    /// ```
    pub const fn plain() -> Self {
        Self {
            edges: Edges::Rough,
            contact: Contact::Off,
            bounce: false,
            reflections: false,
            lamp_shadows: false,
            lamps: Light3d::MOST,
            bloom: 0.0,
            exposure: 0.0,
        }
    }

    /// Choose how edges are drawn. Smooth ones cost about 1 to 2 milliseconds.
    ///
    /// ```
    /// let _pixels = thrum::Look::standard().edges(thrum::Edges::Rough);
    /// ```
    #[must_use]
    pub const fn edges(mut self, edges: Edges) -> Self {
        self.edges = edges;
        self
    }

    /// Choose how the places light cannot reach are darkened. From the screen it costs about 0.3
    /// milliseconds beside the bounce, and by rays several more.
    ///
    /// ```
    /// let _flat = thrum::Look::standard().contact(thrum::Contact::Off);
    /// ```
    #[must_use]
    pub const fn contact(mut self, contact: Contact) -> Self {
        self.contact = contact;
        self
    }

    /// Let lit surfaces light what is near them, as a red wall warms the floor at its foot. Without
    /// it a room is lit only by its lamps and the sky. It costs about 3 milliseconds, the most of
    /// any part.
    ///
    /// ```
    /// let _direct = thrum::Look::standard().bounce(false);
    /// ```
    #[must_use]
    pub const fn bounce(mut self, on: bool) -> Self {
        self.bounce = on;
        self
    }

    /// Show what the camera sees in smooth surfaces. Without it they show only the sky. It costs
    /// about 0.5 to 3 milliseconds, more where much of the floor is smooth.
    ///
    /// ```
    /// let _dull = thrum::Look::standard().reflections(false);
    /// ```
    #[must_use]
    pub const fn reflections(mut self, on: bool) -> Self {
        self.reflections = on;
        self
    }

    /// Let things cast shadows from a [`Light3d`]. It needs a device with rays; elsewhere a lamp
    /// shines through what is in its way. It costs about 1 millisecond in a
    /// street of 12 lamps.
    ///
    /// ```
    /// let _through = thrum::Look::standard().lamp_shadows(false);
    /// ```
    #[must_use]
    pub const fn lamp_shadows(mut self, on: bool) -> Self {
        self.lamp_shadows = on;
        self
    }

    /// The most lamps one picture shows, up to 256. When a scene holds more, the ones that matter
    /// least from the camera are left out, and the screen's diagnostics say so.
    ///
    /// ```
    /// let _city = thrum::Look::standard().lamps(200);
    /// ```
    #[must_use]
    pub const fn lamps(mut self, most: u32) -> Self {
        self.lamps = if most > 256 { 256 } else { most };
        self
    }

    /// Set how far the glow round something bright spreads its light: 0 not at all, 1 gently, and
    /// more for a dreamlike picture, up to 10. It costs about 0.5 milliseconds.
    ///
    /// ```
    /// let _dream = thrum::Look::standard().bloom(3.0);
    /// ```
    #[must_use]
    pub const fn bloom(mut self, amount: f32) -> Self {
        // A `const fn` has no `clamp`; a value that is not a number reads as none.
        self.bloom = if amount > 10.0 {
            10.0
        } else if amount > 0.0 {
            amount
        } else {
            0.0
        };
        self
    }

    /// Make every picture brighter or darker than the eye would have it, in stops. One stop up is
    /// twice the light.
    ///
    /// ```
    /// let _gloomy = thrum::Look::standard().exposure(-1.0);
    /// ```
    #[must_use]
    pub const fn exposure(mut self, stops: f32) -> Self {
        self.exposure = if stops > -8.0 && stops < 8.0 {
            stops
        } else {
            0.0
        };
        self
    }
}

#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
mod drawn {
    use super::{Contact, Edges, Look};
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
                    bloom_intensity: (standard.camera_effects.bloom_intensity * self.bloom)
                        .min(1.0),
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
}
