//! The valley, what stands in it, who goes through it and the kite over it.

use thrum::prelude::*;

/// The layer the ground, the cabin and the crate are solid on.
pub const GROUND: Layer = Layer::new("ground");
/// The layer the trunks are solid on.
pub const TREES: Layer = Layer::new("trees");

const LAND: Noise = Noise::new(23);
/// The river's way through the valley, from the hills in the north to the south edge.
const RIVER: [(i32, i32); 7] = [
    (-60, -505),
    (-30, -340),
    (45, -210),
    (20, -90),
    (-45, 40),
    (-20, 200),
    (30, 505),
];
/// Where the cabin stands in its clearing, and the post that the kite is tied to.
pub const CABIN: (i32, i32) = (40, 24);
/// Where the kite is tied.
pub const POST: (i32, i32) = (18, 40);
/// The kite's string, in metres.
pub const STRING: i32 = 34;

/// Where the wood can be seen from: a walker's own eyes on the way through it, under a tree looking
/// up, along the edge of the clearing, a hill 380 m off, and over the trees.
pub const VIEWS: [&str; 5] = ["foot", "below", "edge", "hill", "air"];

/// The wood, seen through a walker's own eyes unless it says from where else.
#[derive(Scene)]
pub struct Woods {
    /// One of [`VIEWS`], counted from none.
    pub view: u32,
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
    /// How many degrees the Sun is to the right of north.
    pub bearing: i32,
    /// The metres between two trees, 7 unless it says more.
    pub apart: Num,
}

impl Default for Woods {
    fn default() -> Self {
        Self {
            view: 0,
            pace: 2,
            turns: 0,
            wind: 5,
            cloud: num(0.25),
            sun: 42,
            bearing: 70,
            apart: num(7.0),
        }
    }
}

/// Who goes through the wood, and the camera with him.
#[derive(Component)]
pub struct Walker;

/// What flies over the clearing on a string.
#[derive(Component, Default)]
pub struct Kite {
    /// How fast it goes.
    pub going: Vec3,
    /// Where its string is tied.
    pub tied: Vec3,
}

/// A broad valley that falls to the south, with hills to either side.
fn height(x: Num, z: Num) -> Num {
    let away = ((x.abs() - 50) / 170).clamp(0, 1);
    let side = x.abs() / 300;
    LAND.hills(x, z, 260) * 11 * away
        + LAND.hills(z, x, 70) * (num(0.4) + num(1.4) * away)
        + side * side * 34
        + (num(512.0) - z) / 90
}

/// The ground: grass, the forest's floor in wide patches, and rock where it is steep.
pub fn land() -> Terrain {
    Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(
            Soil::new(SoilAsset::GRASS)
                .patchy(40, 0.35)
                .grass(0.5)
                .dry(0.5),
        )
        .soil(Soil::new(SoilAsset::MUD).patchy(17, 0.18))
        .soil(Soil::new(SoilAsset::ROCK).repeats(4).steep(33, 42))
}

/// A pine: a trunk and three skirts of needles.
#[must_use]
pub fn pine() -> Plants {
    let needles = |width: Num, tall: Num, green: u32| {
        Model::cone(width, tall)
            .standing()
            .material(Color::hex(green))
    };
    Plants::of(Model::cylinder(0.32, 4).material(Color::hex(0x5a_43_33)))
        .with(
            needles(num(2.1), num(4.6), 0x2c_4f_2e),
            vec3(0, num(1.7), 0),
        )
        .with(
            needles(num(1.65), num(4.2), 0x32_59_33),
            vec3(0, num(4.4), 0),
        )
        .with(
            needles(num(1.1), num(3.9), 0x3a_64_39),
            vec3(0, num(7.0), 0),
        )
}

/// An oak: a trunk and a crown of three rounds.
#[must_use]
pub fn oak() -> Plants {
    let round = |across: Num, green: u32| Model::sphere(across).material(Color::hex(green));
    Plants::of(Model::cylinder(0.42, 4).material(Color::hex(0x5b_4a_38)))
        .with(round(num(2.7), 0x4a_6b_2a), vec3(0, num(5.6), 0))
        .with(
            round(num(1.9), 0x55_78_30),
            vec3(num(1.5), num(6.9), num(0.6)),
        )
        .with(
            round(num(1.7), 0x43_62_27),
            vec3(num(-1.3), num(6.4), num(-0.9)),
        )
}

/// A place on the way through the wood, so many metres from where the walk begins.
fn ride(along: i32) -> (Num, Num) {
    (70 - num(0.208) * along, 150 - num(0.978) * along)
}

fn kept_clear(plants: Plants, apart: Num) -> Plants {
    let apart = if apart > 0 { apart } else { num(7.0) };
    let plants = plants
        .apart(apart)
        .solid(0.35, TREES)
        .keep_clear((26, 34), 34)
        .keep_clear((-330, 130), 16)
        .keep_clear((-318, 126), 16);
    // The ride that a walker goes on.
    (0..8).fold(plants, |plants, step| plants.keep_clear(ride(step * 5), 4))
}

/// The crate beside the cabin.
pub const CRATE: (i32, i32) = (-18, 96);

/// Pour the river, build the cabin and put down the crate, and then plant round them.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn build(place: Res<'_, Woods>, mut level: LevelMut3d<'_>) {
    level.pour(Water::river(RIVER).width(9));
    let floor = |(x, z): (i32, i32)| height(x.into(), z.into());
    let (x, z) = CABIN;
    let foot = floor(CABIN) - num(0.4);
    let turned = |at: Vec3| Transform3d::from(at).turned_y(Angle::degrees(24));
    let logs = Material::from(Color::hex(0x74_55_3a));
    level.add(
        Model::cuboid(8, 4, 6).standing().material(logs),
        turned(vec3(x, foot, z)),
        GROUND,
    );
    level.add(
        Model::cone(6, 3)
            .standing()
            .material(Color::hex(0x5d_36_2b)),
        turned(vec3(x, foot + 4, z)),
        GROUND,
    );
    let (x, z) = CRATE;
    let foot = floor(CRATE);
    level.add(
        Model::cuboid(9, 3, 9)
            .standing()
            .material(Color::hex(0xa0_7a_4a)),
        Transform3d::at(x, foot - num(0.2), z),
        GROUND,
    );
    let (x, z) = POST;
    let post = Model::cylinder(0.08, 1.4).standing().material(logs);
    level.add(post, Transform3d::at(x, floor(POST), z), GROUND);
    level.plant(kept_clear(pine(), place.apart * num(1.2)));
    level.plant(kept_clear(oak(), place.apart * num(1.7)).seed(4));
}

/// Set the walker where the scene is seen from, and the kite on its string.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn set_out(
    level: Level3d<'_>,
    place: Res<'_, Woods>,
    mut weather: ResMut<'_, Weather>,
    mut entities: Entities<'_>,
) {
    weather.set_wind(vec3(num(0.8), 0, num(-0.6)) * place.wind);
    weather.set_cover(place.cloud);
    let (at, turn) = [
        ((70, 150), 12),
        ((66, 98), 0),
        ((8, 62), 62),
        ((-330, 130), -68),
        ((0, 330), 4),
    ][(place.view as usize).min(VIEWS.len() - 1)];
    let at = on_ground(level, vec3(at.0, 0, at.1));
    entities.spawn((Walker, Transform3d::from(at).turned_y(Angle::degrees(turn))));
    let tied = on_ground(level, vec3(POST.0, 0, POST.1)) + Vec3::UP * num(1.2);
    entities.spawn((
        Kite {
            going: Vec3::ZERO,
            tied,
        },
        Transform3d::from(tied + vec3(6, 3, -4)),
        Model::cuboid(1.8, 0.05, 2.4).material(Color::hex(0xd8_3a_2a)),
    ));
}

/// Go on through the wood.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn go(
    level: Level3d<'_>,
    mut walker: Single<'_, &mut Transform3d, With<Walker>>,
    place: Res<'_, Woods>,
    tick: Tick,
) {
    if place.pace == 0 {
        return;
    }
    let turn = Rot3::about_y(Angle::degrees(place.turns) * tick.dt());
    walker.rotation = turn * walker.rotation;
    let ahead = walker.rotation.rotate(vec3(0, 0, -1));
    walker.position = on_ground(level, walker.position + ahead * place.pace * tick.dt());
}

/// The wind that the trees lean in carries the kite and lifts it, and its string holds it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn fly(
    level: Level3d<'_>,
    weather: Res<'_, Weather>,
    kite: Single<'_, (&mut Kite, &mut Transform3d)>,
    tick: Tick,
) {
    let (kite, at) = kite.into_inner();
    let tied = kite.tied;
    let wind = weather.wind_at(at.position);
    let blown = wind - kite.going;
    let lift = (blown.x * blown.x + blown.z * blown.z) * num(0.45);
    let pull = blown * num(1.4) + Vec3::UP * (lift.min(80) - num(9.8));
    kite.going += pull * tick.dt();
    let mut next = at.position + kite.going * tick.dt();
    let line = next - tied;
    if line.length() > STRING {
        next = tied + line.normalized_or_zero() * STRING;
        kite.going = (next - at.position) / tick.dt();
    }
    let ground = level.ground_height(next.x, next.z).unwrap_or(next.y);
    if next.y < ground + num(0.3) {
        next.y = ground + num(0.3);
        kite.going = Vec3::ZERO;
    }
    at.position = next;
}

/// The place on the ground there, under any trunk: `ground_height` would answer with the trunk's top.
fn on_ground(level: Level3d<'_>, at: Vec3) -> Vec3 {
    let down = level.ray(vec3(at.x, 200, at.z), vec3(at.x, -200, at.z));
    down.on(GROUND).first_hit().map_or(at, |hit| hit.point)
}
