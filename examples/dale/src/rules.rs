//! The dale's ground, and the runner who goes down it.

use crate::art;
use thrum::prelude::*;

/// The layer the dale is solid on.
pub const GROUND: Layer = Layer::new("ground");

const LAND: Noise = Noise::new(44);

/// The dale, seen through a walker's own eyes unless it says from where else.
#[derive(Scene, Default)]
pub struct Dale {
    /// From behind a runner.
    pub behind: bool,
    /// From so many metres up.
    pub above: i32,
    /// Whether the Sun is about to set.
    pub low_sun: bool,
    /// Hold the runner, and so the camera, still.
    pub still: bool,
}

/// Who goes down the dale, and the camera with him.
#[derive(Component)]
pub struct Runner;

/// Where the bottom of the dale runs: how far east it is at each distance south.
fn middle(z: Num) -> Num {
    Angle::turns(z / 700).sin() * 60 + Angle::turns(z / 310).sin() * 18
}

/// From 0 to 1 over `wide` metres, with no edge at either end.
fn rise(way: Num, wide: i32) -> Num {
    let share = (way / wide).max(num(0.0)).min(num(1.0));
    share * share * (num(3.0) - share * 2)
}

fn height(x: Num, z: Num) -> Num {
    // Hills on either side, and across both ends so that nobody sees where the ground stops.
    let side = rise((x - middle(z)).abs(), 330).max(rise(z.abs() - 290, 200));
    side * 130
        + LAND.ridges(x, z, 380) * (num(3.0) + side * 60)
        + LAND.hills(x, z, 70) * (num(0.9) + side * 5)
        + LAND.hills(z, x, 11) * 0.22
}

/// The ground: grass, rock where it is steep, snow where it is high but not on its cliffs, and mud
/// along the track, whose map `assets/track.py` paints.
pub fn land() -> Terrain {
    let rock = || Soil::new(SoilAsset::ROCK).repeats(4);
    Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(SoilAsset::MUD).painted(art::TRACK_MAP))
        .soil(rock().steep(31, 41))
        .soil(Soil::new(SoilAsset::SNOW).above(96, 136))
        .soil(rock().steep(41, 52))
}

/// Set the runner at the head of the dale.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn set_out(level: Level3d<'_>, place: Res<'_, Dale>, mut entities: Entities<'_>) {
    let start = num(270.0);
    let at = vec3(middle(start), 0, start);
    let at = Transform3d::from(on_ground(level, at));
    // Nobody sees himself through his own eyes, and from high up he is a speck.
    let body = Model::capsule(0.35, 1.8).standing();
    if place.behind {
        entities.spawn((Runner, at, body.material(Color::hex(0xc8_50_28))));
    } else {
        entities.spawn((Runner, at));
    }
}

/// Walk down the middle of the dale, or run, or fly over it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn run(
    level: Level3d<'_>,
    mut runner: Single<'_, &mut Transform3d, With<Runner>>,
    place: Res<'_, Dale>,
    tick: Tick,
) {
    if place.still {
        return;
    }
    let pace = match (place.behind, place.above) {
        (true, _) => num(6.0),
        (_, 0) => num(1.8),
        _ => num(14.0),
    };
    let z = runner.position.z - pace * tick.dt();
    runner.position = on_ground(level, vec3(middle(z), 0, z));
}

fn on_ground(level: Level3d<'_>, at: Vec3) -> Vec3 {
    vec3(at.x, level.ground_height(at.x, at.z).unwrap_or(at.y), at.z)
}
