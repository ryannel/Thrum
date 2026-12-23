//! Thrum starter: a small ruined place under a physically based sky. A wall with a doorway,
//! paving, rocks, a lamp and a copper pot, with no rendering option set: what is on screen is
//! what a new scene gets.
//!
//! `./dev starter` opens the Mac window with its panel and saved parameter/material reloads.
//! `./dev starter --web` serves the same scene in Chrome. Its DOM controls are live, and
//! `?params=starter.params.json` applies a parameter file.
//! Both commands re-cook saved files under `assets/`. See README.md.

fn main() {
    thrum_app::sky::run(
        thrum_app::Config::new("thrum-starter", "Thrum starter"),
        scene::build,
    );
}

mod scene {
    use thrum_app::sky::{
        Camera, Controls, CookedMaterial, DEFAULT_GROUND, Display, MeshPlacement, PointLight,
        SkyBuildError, SkyGame,
    };

    /// Where the lamp hangs, in metres: beside the doorway, on the wall.
    const LAMP: [f32; 3] = [2.05, 2.0, -1.02];

    pub(crate) fn build() -> Result<SkyGame, SkyBuildError> {
        let mut controls = Controls::new();
        let elevation = controls
            .slider("sun.elevation", "Sun elevation", -20.0..=60.0)
            .default(38.0)
            .step(0.5)
            .display(Display::plain(1, "°"))
            .add()?;
        let azimuth = controls
            .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
            .default(115.0)
            .step(1.0)
            .display(Display::plain(0, "°"))
            .add()?;
        // False colour by exposure, one band per stop: grey is a metered mid-grey card.
        let zones = controls.toggle("display.exposure_zones", "Exposure zones", false)?;

        let mut meshes = vec![
            thing("wall", [0.46, 0.40, 0.31], 0.9, 0.0),
            thing("paving", [0.36, 0.34, 0.31], 0.8, 0.0),
            thing("earth", DEFAULT_GROUND, 0.95, 0.0),
            thing("lamp", [0.09, 0.09, 0.10], 0.5, 0.6).at(LAMP),
            thing("lamp-glass", [1.0; 3], 0.4, 0.0).at(LAMP),
            thing("pot", [0.93, 0.52, 0.34], 0.24, 1.0).at([-1.05, 0.02, -0.3]),
        ];
        // Rocks rest on their lowest point: position, turn and size.
        for (x, z, turn, size) in [
            (-2.1, 1.3, 20.0, 0.42),
            (-1.75, 2.0, 140.0, 0.2),
            (2.9, 0.4, 75.0, 0.5),
            (3.5, 1.5, 200.0, 0.22),
            (-5.6, -2.6, 310.0, 1.5),
            (6.8, -6.5, 100.0, 2.3),
        ] {
            let rock = thing("rock", [0.33, 0.30, 0.26], 0.88, 0.0);
            meshes.push(
                rock.yaw_degrees(turn)
                    .scale(size)
                    .at([x, -0.05, z])
                    .on_ground(),
            );
        }

        let camera = Camera::look_at([2.6, 1.6, 6.2], [-0.25, 1.15, -0.8], 46.0);
        let game = SkyGame::new(controls, camera, move |controls, sky| {
            sky.sun_elevation_degrees = controls.get(elevation);
            sky.sun_azimuth_degrees = controls.get(azimuth);
            sky.exposure_zones = controls.is_on(zones);
        });
        Ok(game
            .with_local_lights(vec![PointLight {
                position: LAMP,
                radius: 9.0,
                candela: [16.0, 10.0, 4.5],
                ..PointLight::DARK
            }])
            .with_meshes_and_material(
                meshes,
                Some(("material.wgsl", include_str!("../material.wgsl"))),
            )?)
    }

    /// A mesh from `assets/meshes` with a plain material: linear colour, roughness, metalness.
    fn thing(mesh: &str, [r, g, b]: [f32; 3], roughness: f32, metalness: f32) -> MeshPlacement {
        MeshPlacement::new(format!("meshes/{mesh}"), "textures/white").material(CookedMaterial {
            base_colour: [r, g, b, 1.0],
            roughness,
            metalness,
        })
    }
}
