use std::f32::consts::PI;

use thrum_app::sky::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, Camera, Controls, CookedMaterial, Look,
    MeshPlacement, SkyBuildError, SkyGame,
};

pub(super) const EXTENT: [u32; 2] = [1280, 720];
/// The low walking orbit, during which the Sun sweeps from a grazing dawn angle to mid-morning.
pub(super) const ROUTE_SECONDS: f32 = 12.0;
/// Ambient occlusion radius in metres: a hand's width to an arm's length of contact.
pub(super) const RADIUS: f32 = 0.8;
const FOV: f32 = 50.0;
const STONE: CookedMaterial = CookedMaterial {
    base_colour: [0.46, 0.43, 0.39, 1.0],
    roughness: 0.84,
    metalness: 0.0,
};
const BARK: CookedMaterial = CookedMaterial {
    base_colour: [0.34, 0.26, 0.19, 1.0],
    roughness: 0.9,
    metalness: 0.0,
};
const SOIL: CookedMaterial = CookedMaterial {
    base_colour: [0.36, 0.31, 0.24, 1.0],
    roughness: 0.95,
    metalness: 0.0,
};
/// Boulders: x, z, scale, yaw in degrees and how far they sink into the soil (metres).
const BOULDERS: [(f32, f32, f32, f32, f32); 6] = [
    (0.0, 0.0, 0.9, 20.0, 0.12),
    (1.6, -0.9, 0.55, 140.0, 0.06),
    (-1.5, -0.6, 0.65, 250.0, 0.1),
    (0.7, 1.4, 0.4, 75.0, 0.04),
    (-0.6, 1.6, 0.32, 310.0, 0.03),
    (2.4, 1.0, 0.3, 190.0, 0.02),
];
/// Roots: x, z, scale, bearing in degrees and tilt from horizontal (degrees), half buried.
const ROOTS: [(f32, f32, f32, f32, f32); 7] = [
    (-0.9, 0.8, 0.42, 30.0, 4.0),
    (-1.2, 0.2, 0.36, 100.0, 6.0),
    (-0.4, 1.0, 0.3, 160.0, 3.0),
    (0.9, 0.5, 0.33, 220.0, 5.0),
    (1.0, -0.2, 0.38, 300.0, 2.0),
    (-0.3, -1.1, 0.34, 10.0, 7.0),
    (0.4, -1.4, 0.28, 260.0, 4.0),
];

/// Contact occlusion by placement height and facing: lower faces of rocks and roots that turn
/// away from the sky, near the soil. The soil itself faces up and keeps 1.
const CONTACT: &str = "fn grove_contact(at: CookedSurfacePoint) -> f32 {
    let near = 1.0 - smoothstep(0.0, 0.45, at.world.y);
    let side = 1.0 - smoothstep(0.55, 0.95, at.normal.y);
    return 1.0 - 0.72 * near * side;
}
";
/// Material occlusion: the contact factor scales ambient light alone.
pub(super) const OCCLUDED_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.occlusion = surface.occlusion * grove_contact(at);
    return out;
}
";
/// The control: the same contact factor painted into the base colour, which also darkens
/// direct sunlight.
pub(super) const ALBEDO_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(surface.base_colour.rgb * grove_contact(at), surface.base_colour.a);
    return out;
}
";

/// Ambient occlusion and surface treatment for one proof arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Arm {
    pub(super) ao: Option<AmbientOcclusionMethod>,
    pub(super) surface: Surface,
}

/// How contacts are darkened on the cooked surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Surface {
    /// No material treatment.
    Plain,
    /// Material occlusion: a greyscale occlusion map, a placement factor and the contact hook.
    Occlusion,
    /// The control: the contact factor darkens the base colour.
    Albedo,
}

impl Arm {
    pub(super) fn selected() -> Result<Self, SkyBuildError> {
        let ao = match setting("ao").as_deref().unwrap_or("screen") {
            "off" => None,
            "screen" => Some(AmbientOcclusionMethod::ScreenSpace),
            "traced" => Some(AmbientOcclusionMethod::Traced),
            value => return Err(unknown("ao", value, "off, screen or traced")),
        };
        let surface = match setting("surface").as_deref().unwrap_or("occlusion") {
            "plain" => Surface::Plain,
            "occlusion" => Surface::Occlusion,
            "albedo" => Surface::Albedo,
            value => return Err(unknown("surface", value, "plain, occlusion or albedo")),
        };
        Ok(Self { ao, surface })
    }

    pub(super) fn request(self) -> AmbientOcclusionRequest {
        self.ao.map_or(AmbientOcclusionRequest::Off, |preferred| {
            AmbientOcclusionRequest::Radius {
                metres: RADIUS,
                preferred,
            }
        })
    }

    fn hook(self) -> Option<(&'static str, String)> {
        let hook = match self.surface {
            Surface::Plain => return None,
            Surface::Occlusion => ("grove_occlusion.wgsl", OCCLUDED_HOOK),
            Surface::Albedo => ("grove_albedo.wgsl", ALBEDO_HOOK),
        };
        Some((hook.0, format!("{}\n{CONTACT}", hook.1)))
    }
}

fn unknown(key: &str, value: &str, expected: &str) -> SkyBuildError {
    SkyBuildError::Scene(format!("unknown {key}={value}; use {expected}").into())
}

/// A proof setting: `THRUM_GROVE_<KEY>` natively, `?key=` in the browser.
pub(super) fn setting(key: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::var(format!("THRUM_GROVE_{}", key.to_ascii_uppercase())).ok();
    #[cfg(target_arch = "wasm32")]
    web_sys::window()?
        .location()
        .search()
        .ok()?
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(name, value)| (name == key).then(|| value.to_owned()))
}

/// The soil, boulders and half-buried roots.
fn placements(surface: Surface) -> Vec<MeshPlacement> {
    let mut meshes = vec![MeshPlacement::new("meshes/ground", "textures/white").material(SOIL)];
    for (x, z, scale, yaw, sink) in BOULDERS {
        let rock = MeshPlacement::new("meshes/rock", "textures/white")
            .scale(scale)
            .yaw_degrees(yaw)
            .at([x, -sink, z])
            .material(STONE);
        meshes.push(if surface == Surface::Occlusion {
            rock.occlusion(0.92).occlusion_texture("textures/rock_ao")
        } else {
            rock
        });
    }
    for (x, z, scale, bearing, tilt) in ROOTS {
        // The post stands 2.45 units tall: lay it nearly flat, then sink its axis to the soil.
        let thickness = 0.18 * scale;
        meshes.push(
            MeshPlacement::new("meshes/post", "textures/white")
                .scale(scale)
                .rotate_degrees([1.0, 0.0, 0.0], 90.0 - tilt)
                .yaw_degrees(bearing)
                .at([x, -thickness * 0.4, z])
                .material(BARK),
        );
    }
    meshes
}

/// Build the scene for the selected arm. `temporal` keeps reconstruction on; fixed stills
/// turn it off to compare exact pixels.
pub(super) fn build(temporal: bool) -> Result<SkyGame, SkyBuildError> {
    let arm = Arm::selected()?;
    let mut controls = Controls::new();
    let route = controls
        .slider("camera.route", "Route time", 0.0..=ROUTE_SECONDS)
        .default(1.0)
        .step(0.001)
        .add()?;
    let light = controls
        .slider("sun.sweep", "Sun sweep", 0.0..=1.0)
        .default(0.1)
        .step(0.001)
        .add()?;
    let game = SkyGame::new(controls, camera(1.0), move |c, sky| {
        let [elevation, azimuth] = sun(c.get(light));
        sky.sun_elevation_degrees = elevation;
        sky.sun_azimuth_degrees = azimuth;
        sky.temporal_inputs = temporal;
        sky.camera = camera(c.get(route));
    })
    .with_look(Look::reference())
    .with_ground(None)
    .with_temporal_sampling(temporal)
    .with_ambient_occlusion(arm.request())
    .map_err(|error| SkyBuildError::Scene(error.to_string().into()))?;
    let hook = arm.hook();
    let initial = hook.as_ref().map(|(name, source)| (*name, source.as_str()));
    let (game, _) = game.with_cooked_scene(placements(arm.surface), initial, |_| {})?;
    Ok(game)
}

/// The Sun along its sweep: a grazing 4° dawn light from the east-south-east rising to 34° in
/// the south-east, so cast shade crosses the boulders and roots.
pub(super) fn sun(sweep: f32) -> [f32; 2] {
    let t = sweep.clamp(0.0, 1.0);
    [4.0 + 30.0 * t, 105.0 + 45.0 * t]
}

/// The camera at `seconds` along the route: a low walking orbit at eye height 1.2 m, closing
/// from 4.6 m to 3.2 m around the grove with a gentle step bob.
pub(super) fn camera(seconds: f32) -> Camera {
    let t = seconds.clamp(0.0, ROUTE_SECONDS) / ROUTE_SECONDS;
    let bearing = f32::to_radians(200.0 + 150.0 * t);
    let radius = 4.6 - 1.4 * t;
    let bob = 0.025 * (2.0 * PI * seconds * 1.8).sin();
    let eye = [radius * bearing.sin(), 1.2 + bob, radius * bearing.cos()];
    Camera::look_at(eye, [0.0, 0.25, 0.0], FOV)
}
