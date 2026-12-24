//! The valley's ground and water, the leaves that ride them, and somebody who wades in.

use thrum::prelude::*;

/// The layer the valley is solid on.
pub const GROUND: Layer = Layer::new("ground");

/// The valley, seen from behind whoever walks in it unless it says from where else.
#[derive(Scene, Default)]
pub struct Valley {
    /// One of [`VIEWS`](crate::VIEWS), counted from one. None is the walker's own.
    pub view: u32,
    /// Whether the Sun is about to set.
    pub low_sun: bool,
    /// Whether a storm blows over it.
    pub storm: bool,
    /// Leave its water out, to see what that costs.
    pub dry: bool,
}

/// What rides the water.
#[derive(Component)]
pub struct Leaf;

/// Who walks here.
#[derive(Component, Default)]
pub struct Walker {
    fall: Num,
}

/// How the walker is told to go.
#[derive(Actions)]
pub struct Steer {
    /// Along the ground, or the water.
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    pub go: Stick,
    /// Which way is ahead.
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    #[aim(pitch = -70.0..=40.0)]
    pub look: Aim,
}

/// A valley that falls gently to the south, with a hollow near that end.
fn height(x: Num, z: Num) -> Num {
    let sides = x * x / 200;
    let fall = (z - 60).abs() / 100;
    let hollow = (Num::ONE - (x * x + (z - 60) * (z - 60)) / 2000).max(Num::ZERO) * 4;
    sides + fall - hollow
}

/// The ground before any water cuts it.
pub fn land() -> Terrain {
    Terrain::shaped(256, 1, height)
        .material(SoilAsset::GRASS)
        .shore(SoilAsset::GRAVEL)
        .steep(SoilAsset::ROCK)
}

/// Pour the lake and the river, and stand a few stones and trees about.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn pour(mut level: LevelMut3d<'_>, place: Res<'_, Valley>) {
    if !place.dry {
        level.pour(Water::lake((0, 60)));
        let course = [(6, -120), (-8, -70), (8, -20), (0, 20)];
        level.pour(Water::river(course).width(6).depth(0.6));
    }
    let stone = Color::hex(0x77_746c);
    for (x, z, size) in [
        (-16, 34, 3),
        (13, 31, 2),
        (9, 6, 2),
        (-3, -8, 1),
        (20, 50, 4),
    ] {
        let at = vec3(x, height(x.into(), z.into()), z);
        level.add(Model::sphere(size).material(stone), at, GROUND);
    }
    let trees = [
        (-26, 44),
        (-30, 60),
        (24, 36),
        (12, -30),
        (-14, -60),
        (28, 70),
        (16, 10),
        (-12, 5),
    ];
    for (x, z) in trees {
        let foot = height(x.into(), z.into());
        let trunk = Model::cylinder(0.4, 5).material(Color::hex(0x5a_4330));
        let crown = Model::sphere(4).material(Color::hex(0x3f_5f2e));
        level.add(trunk, vec3(x, foot + 2, z), GROUND);
        level.place(crown, vec3(x, foot + 6, z));
    }
}

/// Bring the storm, when one was asked for.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn gather(place: Res<'_, Valley>, mut weather: ResMut<'_, Weather>) {
    if place.storm {
        *weather = Weather::storm();
    }
}

/// Put fifty leaves on the river's first reach, and fifty more near its mouth.
pub fn cast(mut entities: Entities<'_>) {
    const COLOURS: [u32; 4] = [0xc8_612c, 0xd9_a03a, 0x9c_3f22, 0xb8_862f];
    for (index, colour) in (0..100).zip(COLOURS.into_iter().cycle()) {
        let (across, along) = (index * 7 % 10, index * 3 % 50 / 5);
        let at = if index < 50 {
            vec3(num(3.4) + num(0.45) * across, 0, num(0.3) * along - 119)
        } else {
            vec3(num(0.35) * across + num(0.4), 0, num(0.8) * along + 12)
        };
        let turned = Rot3::about(Vec3::UP, Angle::degrees(index * 37));
        entities.spawn((
            Transform3d::from(at).rotated(turned),
            Leaf,
            Model::cuboid(0.16, 0.012, 0.09).material(Color::hex(colour)),
        ));
    }
}

/// Let the water carry its leaves, and the wind push them a little. A leaf turns where the current
/// is faster on one side of it than on the other.
#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
pub fn drift(
    level: Level3d<'_>,
    weather: Res<'_, Weather>,
    mut leaves: Query<'_, &mut Transform3d, With<Leaf>>,
    tick: Tick,
) {
    for at in &mut leaves {
        let here = at.position;
        let Some(water) = level.water(here) else {
            continue;
        };
        let flow = |to: Vec3| {
            level
                .water(here + to)
                .map_or(water.flow, |beside| beside.flow)
        };
        let turn = flow(Vec3::Z).x - flow(-Vec3::Z).x - flow(Vec3::X).z + flow(-Vec3::X).z;
        at.rotation = Rot3::about_y(Angle::degrees(turn * 14 * tick.dt())) * at.rotation;
        at.position += (water.flow + weather.wind_at(here) / 50) * tick.dt();
        at.position.y = water.height;
    }
}

/// Stand whoever joins on the lake's shore.
pub fn arrive(_: Joined, level: Level3d<'_>) -> impl Spawn + use<> {
    let foot = level.ground_height(-20, 26).unwrap_or(Num::ZERO);
    (
        Transform3d::at(-20, foot, 26),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.35, 1.8)
            .standing()
            .material(Color::hex(0xc8_5028)),
        Walker::default(),
    )
}

/// What water makes of a walker's pace: it slows a wader, and the current pushes.
fn wade(pace: Vec3, at: Vec3, water: WaterAt) -> Vec3 {
    let drag = ((water.height - at.y) / 2).max(Num::ZERO).min(num(0.7));
    pace * (Num::ONE - drag) + water.flow * drag
}

/// Walk, wade, and swim where the water is over the shoulders.
pub fn walk(
    at: &mut Transform3d,
    walker: &mut Walker,
    shape: &Collider3d,
    steer: &Steer,
    level: Level3d<'_>,
    tick: Tick,
) {
    let mut pace = steer.look.walk(steer.go) * 5;
    walker.fall -= tick.dt() * 20;
    if let Some(water) = level.water(at.position) {
        pace = wade(pace, at.position, water);
        let under = water.height - at.position.y;
        if under > num(1.3) {
            walker.fall = ((under - num(1.3)) * 3).min(num(1.5));
        }
    }
    let step = vec3(pace.x, walker.fall, pace.z) * tick.dt();
    let moved = level.move_shape(at.position, shape, step).on(GROUND);
    if moved.on_floor() {
        walker.fall = Num::ZERO;
    }
    at.follow(&moved);
}
