//! The meadow's ground, and who goes through it.

use thrum::prelude::*;

/// The layer the meadow is solid on.
pub const GROUND: Layer = Layer::new("ground");

const LAND: Noise = Noise::new(71);

/// The meadow, seen through a walker's own eyes unless it says from where else.
#[derive(Scene)]
pub struct Meadow {
    /// From behind the walker.
    pub behind: bool,
    /// From so many metres up.
    pub above: i32,
    /// How fast the walker goes, in metres a second.
    pub pace: i32,
    /// How many degrees a second the walker turns on the way.
    pub turns: i32,
    /// The wind, in metres a second.
    pub wind: i32,
    /// The share of the sky that is cloud.
    pub cloud: Num,
    /// How many degrees the Sun stands over the horizon.
    pub sun: i32,
    /// How many degrees the Sun is to the right of the way that the walker sets out: 0 is ahead and
    /// 180 behind.
    pub bearing: i32,
}

impl Default for Meadow {
    fn default() -> Self {
        Self {
            behind: false,
            above: 0,
            pace: 2,
            turns: 0,
            wind: 4,
            cloud: num(0.0),
            sun: 50,
            bearing: 120,
        }
    }
}

/// Who goes through the meadow, and the camera with him.
#[derive(Component)]
pub struct Walker;

fn height(x: Num, z: Num) -> Num {
    let away = (x * x + z * z).sqrt() / 420;
    LAND.hills(x, z, 240) * 13
        + LAND.hills(z, x, 60) * num(1.7)
        + LAND.hills(x, z, 13) * num(0.2)
        + LAND.ridges(x, z, 520) * 46 * away.min(num(1.0)) * away.min(num(1.0))
}

/// The ground: grass with nothing said of it, and over it hay with flowers in the hollows, a dry
/// bank, bare earth and rock where it is steep.
pub fn land() -> Terrain {
    let grass = || Soil::new(SoilAsset::GRASS);
    Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(
            grass()
                .patchy(75, 0.3)
                .grass(0.75)
                .flowers(Color::hex(0xf0_c4_20), 7),
        )
        .soil(grass().patchy(130, 0.2).grass(0.6).thick(0.7).dry(0.8))
        .soil(Soil::new(SoilAsset::MUD).patchy(24, 0.09))
        .soil(Soil::new(SoilAsset::ROCK).repeats(4).steep(33, 42))
}

/// Set the walker in the middle of the meadow, under the weather that was asked for.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn set_out(
    level: Level3d<'_>,
    place: Res<'_, Meadow>,
    mut weather: ResMut<'_, Weather>,
    mut entities: Entities<'_>,
) {
    weather.set_wind(vec3(num(0.6), 0, num(0.8)) * place.wind);
    weather.set_cover(place.cloud);
    let at = Transform3d::from(on_ground(level, vec3(0, 0, 120)));
    let body = Model::capsule(0.35, 1.8).standing();
    if place.behind {
        entities.spawn((Walker, at, body.material(Color::hex(0xc8_50_28))));
    } else {
        entities.spawn((Walker, at));
    }
}

/// Go on through the grass.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn go(
    level: Level3d<'_>,
    mut walker: Single<'_, &mut Transform3d, With<Walker>>,
    place: Res<'_, Meadow>,
    tick: Tick,
) {
    let turn = Rot3::about_y(Angle::degrees(place.turns) * tick.dt());
    walker.rotation = turn * walker.rotation;
    let ahead = walker.rotation.rotate(vec3(0, 0, -1));
    walker.position = on_ground(level, walker.position + ahead * place.pace * tick.dt());
}

fn on_ground(level: Level3d<'_>, at: Vec3) -> Vec3 {
    vec3(at.x, level.ground_height(at.x, at.z).unwrap_or(at.y), at.z)
}
