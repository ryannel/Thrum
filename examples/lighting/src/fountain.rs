//! A low jet, its spray and four arcing side jets under an ordinary
//! shadow map. There is intentionally no Sun-path provider in this scene.
use glam::{Vec2, Vec3};
use std::{error::Error, time::Duration};
use thrum_app::sky::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, Camera, ContentStatus, Controls,
    CookedMaterial, MeshPlacement, SkyGame,
};
use thrum_particles::{Appearance, Birth, Emitter, Kind, Particles, Source, Spread};
use thrum_render::extract::SourceTick;

const MIST: usize = 0;
const DROPS: usize = 1;
const NOZZLE: f32 = 0.57;

fn kinds() -> [Kind; 2] {
    [
        Kind {
            capacity: 15360,
            drag: Spread {
                centre: 2.4,
                radius: 0.9,
            },
            gravity: Spread {
                centre: 1.8,
                radius: 0.75,
            },
            wind: Spread::fixed(1.0),
            lifetime: Spread {
                centre: 1.65,
                radius: 0.6,
            },
            appearance: Appearance {
                radius: [0.044, 0.18],
                radius_spread: 0.22,
                opacity: [0.0065, 0.0],
                softness: 1.0,
                stretch: 0.012,
                forward: 0.68,
            },
        },
        Kind {
            capacity: 45056,
            drag: Spread {
                centre: 0.32,
                radius: 0.17,
            },
            gravity: Spread::fixed(9.81),
            wind: Spread::fixed(1.0),
            lifetime: Spread::fixed(1.85),
            appearance: Appearance {
                radius: [0.0035, 0.0028],
                radius_spread: 0.57,
                opacity: [0.77, 0.55],
                softness: 0.58,
                stretch: 0.005,
                forward: 0.32,
            },
        },
    ]
}

// Both pressure and the breeze are world-time cues. Replaying a tick
// must give the same water even under a different camera or frame rate.
struct Fountain {
    breeze: bool,
}

fn rise(tick: u64, first: u64) -> f32 {
    let v = f32::from(u16::try_from(tick.saturating_sub(first).min(60)).expect("one second")) / 60.;
    v * v * (3. - 2. * v)
}

impl Source for Fountain {
    fn wind(&self, source: SourceTick, _at: Vec3) -> Vec2 {
        if self.breeze {
            Vec2::new(3.75, -0.75) * rise(source.tick, 230)
        } else {
            Vec2::ZERO
        }
    }

    fn births(&self, source: SourceTick, out: &mut Emitter<'_>) {
        let pressure = rise(source.tick, 90);
        let speed = 4.1 + 2.65 * pressure;
        // A birth represents the nozzle's travel during one tick.
        // Distribute it along the stream to avoid rows of beads.
        let main = Birth {
            kind: DROPS,
            cause: 1,
            count: 208,
            position: Vec3::new(0., NOZZLE + speed / 120., 0.),
            position_spread: Vec3::new(0.026, speed / 120., 0.026),
            velocity: Vec3::Y * speed,
            velocity_spread: Vec3::new(0.58, 0.68, 0.58),
            level: Some(0.0),
        };
        out.post(main);
        out.post(Birth {
            kind: MIST,
            cause: 2,
            count: 100,
            velocity: Vec3::Y * (0.63 * speed),
            velocity_spread: Vec3::new(1.38, 1.52, 1.38),
            ..main
        });
        for (cause, dir) in [(3, Vec3::X), (4, -Vec3::X), (5, Vec3::Z), (6, -Vec3::Z)] {
            let launch = dir * (0.87 + pressure * 0.36) + Vec3::Y * (speed * 0.63);
            out.post(Birth {
                cause,
                count: 44,
                position: dir * 0.21 + Vec3::Y * (NOZZLE - 0.16) + launch / 120.,
                position_spread: Vec3::new(0.016, launch.y / 120., 0.016),
                velocity: launch,
                velocity_spread: Vec3::new(0.18, 0.43, 0.18),
                ..main
            });
        }
    }
}

fn courtyard() -> Vec<MeshPlacement> {
    let place = |mesh: &str, at: [f32; 3], [r, g, b]: [f32; 3], roughness, metalness| {
        MeshPlacement::new(format!("meshes/{mesh}"), "textures/white")
            .at(at)
            .material(CookedMaterial {
                base_colour: [r, g, b, 1.0],
                roughness,
                metalness,
            })
    };
    let stone = [0.38, 0.29, 0.20];
    let slate = [0.075, 0.123, 0.132];
    let brass = [0.48, 0.29, 0.085];
    let mut scene = vec![
        place("roof", [0., -0.64, 0.], stone, 0.83, 0.).scale(3.),
        place("polished-floor", [0., -0.015, 0.], slate, 0.26, 0.),
        place("room-side", [-1.97, 0., -1.6], stone, 0.88, 0.),
        place("plinth", [0., 0., 0.], slate, 0.46, 0.).scale(0.79),
        place("post", [0., 0., 0.], brass, 0.2, 0.9).scale(NOZZLE / 2.1),
    ];
    for (x, z) in [(0.21, 0.), (-0.21, 0.), (0., 0.21), (0., -0.21)] {
        scene.push(place("post", [x, 0., z], brass, 0.26, 0.85).scale((NOZZLE - 0.16) / 2.1));
    }
    for i in -3_i16..=3 {
        let at = [f32::from(i) * 1.36, 0., -2.73];
        scene.push(place("cloth-bar", at, stone, 0.82, 0.));
    }
    scene
}

fn orbit(seconds: f32) -> Camera {
    let angle = (seconds * std::f32::consts::TAU / 20.0 - 1.25).sin() * 0.89;
    let (sin, cos) = angle.sin_cos();
    Camera::look_at(
        [sin * 4.85, 1.45 + 0.56 * sin, cos * 4.85],
        [0., 1.52, 0.],
        49.,
    )
}

pub(super) fn build(breeze: bool) -> Result<SkyGame, Box<dyn Error>> {
    let mut controls = Controls::new();
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", -8.0..=90.0)
        .default(51.0)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(270.0)
        .add()?;
    let spray = Particles::new(&kinds(), Fountain { breeze })?;
    Ok(SkyGame::new(controls, orbit(0.), move |c, sky| {
        sky.sun_elevation_degrees = c.get(elevation);
        sky.sun_azimuth_degrees = c.get(azimuth);
        sky.temporal_inputs = true;
    })
    .with_ground(None)
    .with_recipe_temporal_sampling()
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?
    .with_ambient_occlusion(AmbientOcclusionRequest::Radius {
        metres: 1.6,
        preferred: AmbientOcclusionMethod::ScreenSpace,
    })?
    .with_endpoint_camera(|endpoint, alpha| {
        let tick = u16::try_from(endpoint.tick % 1200).expect("one orbit");
        orbit((f32::from(tick) - 1.0 + alpha) / 60.)
    })
    .with_meshes(courtyard())?
    .with_contribution(Box::new(spray), || ContentStatus::Drawn(1)))
}
