use thrum_app::sky::{
    Camera, Controls, CookedMaterial, Look, MeshPlacement, SkyBuildError, SkyGame,
};

pub(super) const EXTENT: [u32; 2] = [1280, 720];
pub(super) const WALK_SECONDS: f32 = 12.0;
const STONE: CookedMaterial = CookedMaterial {
    base_colour: [0.24, 0.225, 0.195, 1.0],
    roughness: 0.62,
    metalness: 0.0,
};
const MATERIAL: &str = include_str!("../strata.wgsl");

#[derive(Clone, Copy)]
pub(super) enum Arm {
    Relief { repeat: f32, strength: f32 },
    Neutral { hook: bool },
}

impl Arm {
    pub(super) fn selected() -> Result<Self, SkyBuildError> {
        match setting("detail").as_deref().unwrap_or("on") {
            "on" => {
                let read = |key, default| {
                    setting(key).map_or(Ok(default), |value| {
                        value.parse().map_err(|error: std::num::ParseFloatError| {
                            SkyBuildError::Scene(format!("{key}={value}: {error}").into())
                        })
                    })
                };
                Ok(Self::Relief {
                    repeat: read("repeat", 2.0)?,
                    strength: read("strength", 0.85)?,
                })
            }
            "off" => Ok(Self::Neutral { hook: true }),
            "plain" => Ok(Self::Neutral { hook: false }),
            value => Err(SkyBuildError::Scene(
                format!("unknown detail={value}; use on, off or plain").into(),
            )),
        }
    }

    pub(super) fn placements(self) -> Vec<MeshPlacement> {
        [
            ("meshes/shoulder", -7.0, 0.0, true),
            ("meshes/cliff", 0.0, 0.0, true),
            ("meshes/neutral", 8.0, -0.75, false),
        ]
        .into_iter()
        .map(|(mesh, x, z, can_bind)| {
            let placement = MeshPlacement::new(mesh, "textures/stone")
                .at([x, 0.0, z])
                .material(STONE);
            if let (Self::Relief { repeat, strength }, true) = (self, can_bind) {
                placement
                    .detail_normal("textures/strata")
                    .detail_relief(repeat, strength)
            } else {
                placement
            }
        })
        .collect()
    }

    pub(super) fn hook(self) -> Option<(&'static str, &'static str)> {
        if matches!(self, Self::Neutral { hook: false }) {
            None
        } else {
            Some(("cooked-cliff/strata.wgsl", MATERIAL))
        }
    }
}

pub(super) fn setting(key: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::var(format!("THRUM_CLIFF_{}", key.to_ascii_uppercase())).ok();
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

pub(super) fn build() -> Result<SkyGame, SkyBuildError> {
    let arm = Arm::selected()?;
    Ok(sky()?.with_meshes_and_material(arm.placements(), arm.hook())?)
}

pub(super) fn sky() -> Result<SkyGame, SkyBuildError> {
    let mut controls = Controls::new();
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", 3.0..=50.0)
        .default(20.0)
        .step(0.1)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(108.0)
        .step(0.1)
        .add()?;
    let travel = controls
        .slider("camera.walk", "Walk time", -1.0..=WALK_SECONDS)
        .default(-1.0)
        .step(0.001)
        .add()?;
    // Fixed comparisons inspect exact SDR pixels without history or subpixel jitter.
    // The ordinary launch and the walking proof keep reconstruction on. The slider follows
    // the continuous camera path and must not invalidate the predecessor on every edit.
    let temporal = setting("mode").as_deref() != Some("fixed");
    let game = SkyGame::new(controls, camera(-1.0), move |c, sky| {
        sky.sun_elevation_degrees = c.get(elevation);
        sky.sun_azimuth_degrees = c.get(azimuth);
        sky.temporal_inputs = temporal;
        sky.camera = camera(c.get(travel));
    })
    .with_look(Look::reference());
    Ok(game
        .with_ground(Some([0.17, 0.15, 0.118]))
        .with_temporal_sampling(temporal))
}

fn camera(seconds: f32) -> Camera {
    if seconds < 0.0 {
        return Camera::look_at([1.45, 2.15, 10.1], [1.45, 2.95, 0.0], 47.0);
    }
    let along = (seconds * 1.5).min(7.5);
    let retreat = ((seconds - 5.0).max(0.0) * 1.5).min(10.5);
    Camera::look_at(
        [-4.7 + along, 1.68, 6.1 + retreat],
        [-3.6 + along * 0.86, 2.65, -0.5],
        52.0,
    )
}
