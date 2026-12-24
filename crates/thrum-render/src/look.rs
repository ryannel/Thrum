//! How a 3D scene is rendered, as one value.
//!
//! A [`Look`] holds every rendering choice a scene makes that is not its content: reconstruction,
//! occlusion, bounced light, reflections, camera effects, the display curve, the air and the land
//! the sky sees. [`Look::standard`] is what a new scene gets. [`Look::reference`] is the bare
//! picture, for tests that compare bytes and for costs measured one feature at a time.
//!
//! Whatever hosts a scene uses a look at four points: it opens the device with
//! [`Look::hardware_requests`], fills the scene with [`Look::request`], and each frame passes the
//! view through [`Look::dress`] and the atmosphere through [`Look::light`].
//! [`FrameHost::resolved_look`](crate::runtime::FrameHost::resolved_look) then says what each
//! request became on the device.
//!
//! ```
//! use thrum_render::look::Look;
//! use thrum_render::capabilities::ReflectionsRequest;
//!
//! // The standard look without reflections.
//! let look = Look { reflections: ReflectionsRequest::Off, ..Look::standard() };
//! assert!(look.builds_up_over_frames());
//! assert!(!Look::reference().builds_up_over_frames());
//! ```

use std::fmt;

use crate::{
    atmosphere::{Aerosol, AtmosphereFrame},
    capabilities::{
        AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection,
        CameraChainRequest, CameraChainSelection, CameraEffects, DeviceCapabilities,
        GlobalIlluminationFallback, GlobalIlluminationMethod, GlobalIlluminationRequest,
        GlobalIlluminationSelection, HardwareFeature, HardwareRequest, LampShadowMethod,
        RayProvider, RayStructureSelection, Recipe, ReflectionsRequest, ReflectionsSelection,
        ShadowSelection,
    },
    error::RenderError,
    governor::Order,
    synthetic::{Reconstruction, SdrToneMap, SyntheticScene, SyntheticView},
};

/// How a scene's pixels are sampled and reconstructed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Sampling {
    /// One sample a pixel, with no history and no anti-aliasing.
    #[default]
    Spatial,
    /// Jittered samples reconstructed by the portable temporal resolve.
    Taau,
    /// Jittered samples reconstructed by the best provider the device's recipe has: MetalFX on
    /// the Apple tile recipe and the portable resolve elsewhere.
    Recipe,
    /// [`Self::Recipe`], with the picture governed to hold the display's rate: see
    /// [`Look::gives_way`].
    Governed,
}

impl Sampling {
    /// The reconstruction to prepare on `capabilities`' device.
    #[must_use]
    pub fn reconstruction(self, capabilities: &DeviceCapabilities) -> Reconstruction {
        match self {
            Self::Spatial => Reconstruction::Off,
            Self::Taau => Reconstruction::Taau,
            Self::Recipe | Self::Governed => {
                if capabilities.recipe() == Ok(Recipe::AppleTile) {
                    Reconstruction::MetalFx
                } else {
                    Reconstruction::Taau
                }
            }
        }
    }
}

/// Every rendering choice of a 3D scene. See the [module](self).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// How pixels are sampled and reconstructed.
    pub sampling: Sampling,
    /// Which parts of a [governed](Sampling::Governed) picture give way when it cannot be drawn in
    /// time, first to last.
    pub gives_way: Order,
    /// Darkening where surfaces meet and light cannot reach.
    pub ambient_occlusion: AmbientOcclusionRequest,
    /// Light bounced from lit surfaces. A shader traces the probes' rays where the device has no
    /// hardware rays.
    pub global_illumination: GlobalIlluminationRequest,
    /// Reflections of what the camera sees in smooth surfaces.
    pub reflections: ReflectionsRequest,
    /// Shadows of local lights: traced where the device has hardware rays, drawn elsewhere.
    pub lamp_shadows: bool,
    /// Camera stages to prepare, such as bloom.
    pub camera_chain: CameraChainRequest,
    /// The strength of those stages.
    pub camera_effects: CameraEffects,
    /// The curve from scene light to the display.
    pub tone_map: SdrToneMap,
    /// Whether the exposure meter also reads surfaces facing a low Sun, which a ground meter
    /// over-exposes. It needs the atmosphere's incident meter.
    pub meters_sun_facing: bool,
    /// The haze in the air. `None` keeps the atmosphere profile's own near-clean air, on its
    /// fixed charts.
    pub air: Option<Aerosol>,
    /// Linear colour of the land the sky sees below the horizon, which lights the scene from
    /// below. `None` keeps the planet's 10% grey.
    pub ground: Option<[f32; 3]>,
    /// How many times as bright as it is the daylit sky is drawn, from 1 to 4. It lights the scene
    /// as it is.
    pub sky_brightness: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self::standard()
    }
}

/// Dry, grassy earth: the land below the horizon until a scene names its own.
pub const EARTH: [f32; 3] = [0.16, 0.15, 0.11];

/// How far occlusion and the screen-space bounce search, in metres: about a doorway's depth.
const REACH_M: f32 = 2.0;
/// Bloom mixed into the standard picture: a glow beside a highlight, not a haze.
const BLOOM: f32 = 0.05;
/// Sunlit grass and a clear sky as a photograph shows them: materials are named about this many
/// times as bright as the real ones.
const SKY_BRIGHTNESS: f32 = 2.0;

/// Rays light the probe volume and trace occlusion where the device has them. They also mark the
/// Macs whose own recipe rebuilds a smooth picture best.
const RAY_REQUEST: [HardwareRequest; 1] = [HardwareRequest {
    feature: HardwareFeature::RayQuery,
    required: false,
}];
const RAY_FEATURE: [HardwareFeature; 1] = [HardwareFeature::RayQuery];

impl Look {
    /// The look of a new scene.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            sampling: Sampling::Recipe,
            gives_way: Order::STANDARD,
            ambient_occlusion: AmbientOcclusionRequest::Radius {
                metres: REACH_M,
                preferred: AmbientOcclusionMethod::ScreenSpace,
            },
            global_illumination: GlobalIlluminationRequest::Probes { reach: REACH_M },
            reflections: ReflectionsRequest::Screen,
            lamp_shadows: true,
            camera_chain: CameraChainRequest::NONE.with_bloom(),
            camera_effects: CameraEffects {
                bloom_intensity: BLOOM,
            },
            tone_map: SdrToneMap::Standard,
            meters_sun_facing: true,
            air: Some(Aerosol::ORDINARY),
            ground: Some(EARTH),
            sky_brightness: SKY_BRIGHTNESS,
        }
    }

    /// The bare picture: one exact sample a pixel, the Sun, its shadows and the sky's light, the
    /// neutral display curve, near-clean air and a grey planet. For exact comparisons, registered
    /// reference scenes and cost harnesses, none of which should move when the standard does.
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            sampling: Sampling::Spatial,
            gives_way: Order::STANDARD,
            ambient_occlusion: AmbientOcclusionRequest::Off,
            global_illumination: GlobalIlluminationRequest::Off,
            reflections: ReflectionsRequest::Off,
            lamp_shadows: false,
            camera_chain: CameraChainRequest::NONE,
            camera_effects: CameraEffects {
                bloom_intensity: 0.0,
            },
            tone_map: SdrToneMap::NeutralHighlights,
            meters_sun_facing: false,
            air: None,
            ground: None,
            sky_brightness: 1.0,
        }
    }

    fn wants_rays(&self) -> bool {
        self.sampling == Sampling::Governed
            || self.lamp_shadows
            || matches!(
                self.ambient_occlusion,
                AmbientOcclusionRequest::Radius {
                    preferred: AmbientOcclusionMethod::Traced,
                    ..
                }
            )
            || matches!(
                self.global_illumination,
                GlobalIlluminationRequest::Probes { .. }
            )
    }

    /// Hardware to ask for when opening the device. Nothing here is required: a device without
    /// it draws the look by the named fallbacks.
    #[must_use]
    pub fn hardware_requests(&self) -> &'static [HardwareRequest] {
        if self.wants_rays() { &RAY_REQUEST } else { &[] }
    }

    /// The hardware whose presence makes the Apple tile recipe the better host for this look.
    #[must_use]
    pub fn prefer_apple_tile_with(&self) -> &'static [HardwareFeature] {
        if self.wants_rays() { &RAY_FEATURE } else { &[] }
    }

    /// Whether the picture builds up over submitted frames, so that one frame alone would not
    /// show it.
    #[must_use]
    pub fn builds_up_over_frames(&self) -> bool {
        self.sampling != Sampling::Spatial
            || self.ambient_occlusion != AmbientOcclusionRequest::Off
            || self.global_illumination != GlobalIlluminationRequest::Off
            || self.reflections != ReflectionsRequest::Off
    }

    /// Ask `scene` for this look's features before it is prepared, once its local lights are in
    /// place.
    ///
    /// # Errors
    /// Refuses camera effects whose stage the look does not name.
    pub fn request(&self, scene: &mut SyntheticScene) -> Result<(), RenderError> {
        CameraChainSelection::resolve(self.camera_chain).validate_effects(self.camera_effects)?;
        scene.ambient_occlusion = self.ambient_occlusion;
        scene.global_illumination = self.global_illumination;
        scene.reflections = self.reflections;
        // A scene with no local light has nothing to shade.
        scene.lamp_shadows = self.lamp_shadows && !scene.local_lights.is_empty();
        scene.camera_chain = self.camera_chain;
        scene.view = scene.view.with_camera_effects(self.camera_effects)?;
        Ok(())
    }

    /// Give a frame's view this look's display curve, camera effects and sample position. Set the
    /// view's exposure first: the look also says how its meter reads.
    /// `reconstruction` is what [`Sampling::reconstruction`] chose when the scene was prepared.
    ///
    /// # Errors
    /// Refuses camera effects outside their range.
    pub fn dress(
        &self,
        view: &SyntheticView,
        reconstruction: Reconstruction,
        extent: [u32; 2],
    ) -> Result<SyntheticView, RenderError> {
        let view = view
            .with_sdr_tone_map(self.tone_map)
            .with_sun_facing_meter(self.meters_sun_facing)
            .with_camera_effects(self.camera_effects)?;
        Ok(match reconstruction {
            Reconstruction::MetalFx => view
                .with_temporal_inputs(true)
                .with_metalfx()
                .with_jitter_sequence(0, extent),
            Reconstruction::Taau => view
                .with_temporal_inputs(true)
                .with_reconstruction(true)
                .with_jitter_sequence(0, extent),
            Reconstruction::Off | Reconstruction::Reference => view,
        })
    }

    /// Give a frame's atmosphere this look's air, the land below its horizon and the brightness of
    /// its sky. A frame that already names its air or its land keeps it.
    ///
    /// # Errors
    /// Refuses a ground colour outside 0–1 and a sky brightness outside 1–4.
    pub fn light(&self, frame: AtmosphereFrame) -> Result<AtmosphereFrame, RenderError> {
        let frame = frame.with_sky_brightness(self.sky_brightness)?;
        let frame = match self.air {
            Some(air) if !frame.variable_aerosol() => frame.with_aerosol(air),
            _ => frame,
        };
        match self.ground {
            Some(colour) if !frame.names_ground() => frame.with_ground_colour(colour),
            _ => Ok(frame),
        }
    }
}

/// What a prepared scene's rendering requests became on its device, with the reason for each
/// fallback. Prints as one line.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedLook {
    /// The recipe the scene was prepared for.
    pub recipe: Option<Recipe>,
    /// The reconstruction in use.
    pub reconstruction: Reconstruction,
    /// Ambient occlusion: request, method and fallback.
    pub ambient_occlusion: AmbientOcclusionSelection,
    /// Bounced light: request, method and fallback.
    pub global_illumination: GlobalIlluminationSelection,
    /// Reflections: request and method.
    pub reflections: ReflectionsSelection,
    /// Shadows of the Sun and of local lights: requests, methods and fallback.
    pub shadows: ShadowSelection,
    /// Camera stages prepared.
    pub camera_chain: CameraChainSelection,
    /// Which effect refused to be prepared in a scene that traces rays, and why.
    pub refusal: Option<std::sync::Arc<str>>,
}

/// One part of a look on a device, in words: what was asked, what was chosen and why it differs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LookPart {
    /// The part's name.
    pub part: &'static str,
    /// What the look asks for.
    pub asked: &'static str,
    /// What draws it on this device.
    pub chosen: &'static str,
    /// Why the choice is not what was asked for.
    pub why: Option<String>,
}

const NO_IMAGE_LEFT: &str =
    "the sky, the ground and the water fill every image this device reads in one pass";

fn ray_reason(selection: RayStructureSelection) -> &'static str {
    match selection {
        RayStructureSelection::NotRequested => "no part of the scene asked for rays",
        RayStructureSelection::Enabled => "rays are on",
        RayStructureSelection::MissingRayQuery => "this device offers no hardware rays",
        RayStructureSelection::UnsupportedRecipe => "this device's recipe draws without rays",
        RayStructureSelection::UnsupportedContribution => {
            "an effect in the scene cannot be drawn beside rays"
        }
        RayStructureSelection::PreparationFailed => {
            "the ray shaders or structure could not be made, and the log says why"
        }
    }
}

impl ResolvedLook {
    /// Each part of `look` with what this device draws it with, for a tool that explains a
    /// picture.
    #[must_use]
    pub fn parts(&self, look: &Look) -> Vec<LookPart> {
        const OFF: &str = "off";
        let occlusion = |method| match method {
            AmbientOcclusionMethod::ScreenSpace => "gathered from the screen",
            AmbientOcclusionMethod::Traced => "traced with rays",
        };
        let edges = match look.sampling {
            Sampling::Spatial => "one sample a pixel",
            Sampling::Taau => "rebuilt over frames by TAAU",
            Sampling::Recipe => "rebuilt over frames at full size",
            Sampling::Governed => "rebuilt over frames at the size that holds the display's rate",
        };
        let exposure = |eye| {
            if eye {
                "follows the daylight and what the camera sees"
            } else {
                "follows the daylight"
            }
        };
        let ray_reason = |selection| match (&self.refusal, selection) {
            (
                Some(refusal),
                RayStructureSelection::UnsupportedContribution
                | RayStructureSelection::PreparationFailed,
            ) => {
                format!("{}: {refusal}", ray_reason(selection))
            }
            _ => ray_reason(selection).to_owned(),
        };
        let bounce = self.global_illumination;
        let lamps = self.shadows;
        vec![
            LookPart {
                part: "edges",
                asked: edges,
                chosen: match self.reconstruction {
                    Reconstruction::Off => "one sample a pixel",
                    Reconstruction::Taau => "TAAU",
                    Reconstruction::MetalFx => "MetalFX",
                    Reconstruction::Reference => "reference samples",
                },
                why: None,
            },
            LookPart {
                part: "contact shading",
                asked: match self.ambient_occlusion.requested {
                    AmbientOcclusionRequest::Off => OFF,
                    AmbientOcclusionRequest::Radius { preferred, .. } => occlusion(preferred),
                },
                chosen: self.ambient_occlusion.method.map_or(OFF, occlusion),
                why: self.ambient_occlusion.fallback.map(ray_reason),
            },
            LookPart {
                part: "bounced light",
                asked: match look.global_illumination {
                    GlobalIlluminationRequest::Off => OFF,
                    GlobalIlluminationRequest::Screen { .. } => "from what the camera sees",
                    GlobalIlluminationRequest::Probes { .. } => "from the whole scene, by rays",
                },
                chosen: match bounce.method {
                    None => OFF,
                    Some(GlobalIlluminationMethod::Screen) => "from what the camera sees",
                    Some(GlobalIlluminationMethod::Probes) => match bounce.ray_provider {
                        Some(RayProvider::Compute) => "from the whole scene, by rays in a shader",
                        _ => "from the whole scene, by rays",
                    },
                },
                why: bounce.fallback.map(|reason| match reason {
                    GlobalIlluminationFallback::RayStructure(reason) => ray_reason(reason),
                    GlobalIlluminationFallback::NoSky => "the scene has no sky".to_owned(),
                    GlobalIlluminationFallback::NotMade => {
                        "this device could not make the probes".to_owned()
                    }
                    GlobalIlluminationFallback::NoImageLeft => NO_IMAGE_LEFT.to_owned(),
                }),
            },
            LookPart {
                part: "reflections",
                asked: match look.reflections {
                    ReflectionsRequest::Off => OFF,
                    ReflectionsRequest::Screen => "of what the camera sees",
                },
                chosen: if self.reflections.method.is_some() {
                    "of what the camera sees"
                } else {
                    OFF
                },
                why: self
                    .reflections
                    .gave_way()
                    .then(|| NO_IMAGE_LEFT.to_owned()),
            },
            LookPart {
                part: "lamp shadows",
                asked: if look.lamp_shadows {
                    "traced with rays"
                } else {
                    OFF
                },
                chosen: match lamps.lamps {
                    Some(LampShadowMethod::Traced) => "traced with rays",
                    Some(LampShadowMethod::Drawn) => "drawn round each lamp",
                    None => OFF,
                },
                why: if look.lamp_shadows && !lamps.requested_lamps {
                    Some("the scene holds no lamp".to_owned())
                } else {
                    lamps.fallback.map(ray_reason)
                },
            },
            LookPart {
                part: "exposure",
                asked: exposure(look.camera_chain.eye),
                chosen: exposure(self.camera_chain.eye),
                why: None,
            },
            LookPart {
                part: "bloom",
                asked: if look.camera_chain.bloom { "on" } else { OFF },
                chosen: if self.camera_chain.bloom { "on" } else { OFF },
                why: None,
            },
        ]
    }
}

impl fmt::Display for ResolvedLook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "reconstruction {}",
            match self.reconstruction {
                Reconstruction::Off => "off",
                Reconstruction::Taau => "TAAU",
                Reconstruction::MetalFx => "MetalFX",
                Reconstruction::Reference => "reference",
            }
        )?;
        let occlusion = self.ambient_occlusion;
        match occlusion.method {
            None => f.write_str(", occlusion off")?,
            Some(method) => {
                f.write_str(match method {
                    AmbientOcclusionMethod::ScreenSpace => ", occlusion screen-space",
                    AmbientOcclusionMethod::Traced => ", occlusion traced",
                })?;
                if let Some(reason) = occlusion.fallback {
                    write!(f, " (no traced occlusion: {reason:?})")?;
                }
            }
        }
        let bounce = self.global_illumination;
        match bounce.method {
            None if bounce.fallback.is_some() => {
                write!(f, ", bounced light off ({NO_IMAGE_LEFT})")?;
            }
            None => f.write_str(", bounced light off")?,
            Some(GlobalIlluminationMethod::Screen) => {
                f.write_str(", bounced light screen-space")?;
                if let Some(reason) = bounce.fallback {
                    write!(f, " (no probes: {reason:?})")?;
                }
            }
            Some(GlobalIlluminationMethod::Probes) => {
                f.write_str(", bounced light probes")?;
                if let Some(GlobalIlluminationFallback::RayStructure(reason)) = bounce.fallback {
                    write!(f, " traced in a shader (no hardware rays: {reason:?})")?;
                }
            }
        }
        f.write_str(if self.reflections.method.is_some() {
            ", reflections screen-space"
        } else {
            ", reflections off"
        })?;
        if self.reflections.gave_way() {
            write!(f, " ({NO_IMAGE_LEFT})")?;
        }
        f.write_str(if self.camera_chain.bloom {
            ", bloom on"
        } else {
            ", bloom off"
        })?;
        match self.shadows.lamps {
            Some(LampShadowMethod::Traced) => f.write_str(", lamp shadows traced")?,
            Some(LampShadowMethod::Drawn) => f.write_str(", lamp shadows drawn")?,
            None => {}
        }
        if let Some(recipe) = self.recipe {
            write!(f, "; {recipe:?} recipe")?;
        }
        if let Some(refusal) = &self.refusal {
            write!(f, "; {refusal}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::PLANET_GROUND;

    /// Each host asks a look the same four questions; the standard and the reference must answer
    /// them as their descriptions say.
    #[test]
    fn a_look_states_its_scene_its_view_and_its_hardware() {
        let standard = Look::default();
        let mut scene = SyntheticScene::grid(1).expect("scene");
        standard.request(&mut scene).expect("standard request");
        assert_eq!(scene.reflections, ReflectionsRequest::Screen);
        assert!(scene.camera_chain.bloom);
        assert!(matches!(
            scene.global_illumination,
            GlobalIlluminationRequest::Probes { .. }
        ));
        assert_eq!(standard.hardware_requests(), &RAY_REQUEST);
        assert!(!standard.hardware_requests()[0].required);

        let bare = SyntheticScene::grid(1).expect("scene");
        let mut scene = bare.clone();
        let reference = Look::reference();
        reference.request(&mut scene).expect("reference request");
        assert_eq!(scene.ambient_occlusion, bare.ambient_occlusion);
        assert_eq!(scene.global_illumination, bare.global_illumination);
        assert_eq!(scene.reflections, bare.reflections);
        assert_eq!(scene.camera_chain, bare.camera_chain);
        assert_eq!(scene.view, bare.view);
        assert_eq!(reference.hardware_requests(), &[]);
        assert_eq!(reference.prefer_apple_tile_with(), &[]);

        let dressed = reference
            .dress(&bare.view, Reconstruction::Off, [64, 64])
            .expect("reference view");
        assert_eq!(
            dressed,
            bare.view.with_sdr_tone_map(SdrToneMap::NeutralHighlights)
        );
        let noon =
            AtmosphereFrame::new([0.0, 1.0, 0.0], 127_000.0, [1.0; 3], 2.0, 1).expect("noon");
        let air = |look: Look| look.light(noon).expect("light");
        assert!(!air(reference).variable_aerosol());
        assert_eq!(air(reference).ground_colour(), PLANET_GROUND);
        assert!(air(standard).variable_aerosol());
        assert_eq!(air(standard).ground_colour(), EARTH);
        let grey = noon.with_ground_colour(PLANET_GROUND).expect("grey land");
        assert_eq!(
            standard.light(grey).expect("light").ground_colour(),
            PLANET_GROUND,
            "a scene that names the planet's own grey keeps it"
        );

        let unnamed = Look {
            camera_chain: CameraChainRequest::NONE,
            ..standard
        };
        assert!(
            unnamed.request(&mut scene).is_err(),
            "bloom without its stage"
        );
    }

    /// The one line an agent reads names what ran and why a feature fell back.
    #[test]
    fn a_resolved_look_reads_as_one_line() {
        let look = Look::standard();
        let mut resolved = ResolvedLook {
            recipe: Some(Recipe::Portable),
            reconstruction: Reconstruction::Taau,
            ambient_occlusion: AmbientOcclusionSelection {
                requested: look.ambient_occlusion,
                method: Some(AmbientOcclusionMethod::ScreenSpace),
                ..Default::default()
            },
            global_illumination: GlobalIlluminationSelection::resolve(
                look.global_illumination,
                RayStructureSelection::MissingRayQuery,
                None,
            )
            .expect("bounce"),
            reflections: ReflectionsSelection::resolve(look.reflections),
            shadows: ShadowSelection::resolve(
                crate::capabilities::SunShadowMethod::default(),
                true,
                RayStructureSelection::MissingRayQuery,
            ),
            camera_chain: CameraChainSelection::resolve(look.camera_chain),
            refusal: None,
        };
        assert_eq!(
            resolved.to_string(),
            "reconstruction TAAU, occlusion screen-space, bounced light probes traced in a \
             shader (no hardware rays: MissingRayQuery), reflections screen-space, bloom on, lamp \
             shadows drawn; Portable recipe"
        );
        let parts = resolved.parts(&look);
        let lamps = parts.iter().find(|part| part.part == "lamp shadows");
        assert_eq!(
            lamps,
            Some(&LookPart {
                part: "lamp shadows",
                asked: "traced with rays",
                chosen: "drawn round each lamp",
                why: Some("this device offers no hardware rays".to_owned()),
            })
        );
        assert!(
            parts.iter().all(|part| part.asked == part.chosen
                || part.why.is_some()
                || part.part == "edges")
        );
        resolved.global_illumination.give_way();
        assert!(resolved.to_string().contains("bounced light probes"));
        resolved.global_illumination.method = Some(GlobalIlluminationMethod::Screen);
        resolved.global_illumination.give_way();
        resolved.reflections.method = None;
        for part in ["bounced light", "reflections"] {
            let parts = resolved.parts(&look);
            let found = parts.iter().find(|found| found.part == part);
            let found = found.expect("a part of the look");
            assert_eq!(found.chosen, "off");
            assert_eq!(found.why.as_deref(), Some(NO_IMAGE_LEFT));
            let line = resolved.to_string();
            assert!(
                line.contains(&format!("{part} off ({NO_IMAGE_LEFT})")),
                "{line}"
            );
        }
        resolved.global_illumination = GlobalIlluminationSelection::default();
        assert!(resolved.to_string().contains("bounced light off,"));
    }
}
