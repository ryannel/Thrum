//! The world of both places: who stands where, the gun's shots, the rocket and the car.

use thrum::prelude::*;

/// A dim room with a gun, a wall and a crate.
#[derive(Scene, Default)]
pub struct Room {
    /// Hold the camera at the start of its path.
    pub still: bool,
}

/// Bumpy ground in the Sun, with a rocket and a car.
#[derive(Scene, Default)]
pub struct Track {
    /// Hold the camera at the start of its path.
    pub still: bool,
}

/// It shoots along its own `-z`.
#[derive(Component)]
pub struct Gun {
    /// The shots it has fired.
    pub shots: i32,
}

/// It slides to and fro.
#[derive(Component)]
pub struct Crate;

/// It flies in a corkscrew until its fuse is out.
#[derive(Component)]
pub struct Rocket {
    /// Seconds it still flies.
    pub fuse: Num,
}

/// It slides round a circle.
#[derive(Component)]
pub struct Car;

/// A gun has fired.
#[derive(Event)]
pub struct Shot {
    /// The gun.
    pub gun: Entity,
    /// Where the bullet ended.
    pub to: Vec3,
    /// The way out of what it hit, if it hit something.
    pub wall: Option<Vec3>,
    /// The entity it hit, if that was one.
    pub hit: Option<Entity>,
}

/// A rocket is gone.
#[derive(Event)]
pub struct Burst {
    /// The rocket.
    pub rocket: Entity,
}

const SOLID: Layer = Layer::new("solid");
const PLASTER: Color = Color::rgb(0.62, 0.58, 0.5);
const TIMBER: Color = Color::rgb(0.42, 0.27, 0.14);
/// How long a rocket flies, in seconds.
const FUSE: Num = num(4.0);

/// Floor, walls and ceiling, sixty-four small lamps, the gun on its post and the crate.
pub fn build_room(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
    for (size, at, color) in [
        (
            vec3(10, 0.2, 12),
            vec3(0, -0.1, 0),
            Color::rgb(0.3, 0.27, 0.24),
        ),
        (vec3(10, 0.2, 12), vec3(0, 3.6, 0), PLASTER),
        (vec3(10, 3.5, 0.3), vec3(0, 1.75, -4.15), PLASTER),
        (vec3(10, 3.5, 0.3), vec3(0, 1.75, 6.15), PLASTER),
        (
            vec3(0.3, 3.5, 12),
            vec3(-5.15, 1.75, 0),
            Color::rgb(0.45, 0.2, 0.15),
        ),
        (vec3(0.3, 3.5, 12), vec3(5.15, 1.75, 0), PLASTER),
    ] {
        let block = Model::cuboid(size.x, size.y, size.z).material(color);
        level.add(block, Transform3d::from(at), SOLID);
    }
    for row in 0..8 {
        for lamp in 0..8 {
            let at = vec3(num(1.2) * lamp - num(4.2), 3.4, num(1.2) * row - num(3.4));
            let warm = if (row + lamp) % 2 == 0 {
                Color::rgb(1.0, 0.75, 0.5)
            } else {
                Color::rgb(0.7, 0.8, 1.0)
            };
            entities.spawn((
                Transform3d::from(at),
                Model::sphere(0.04).material(Material::glowing(warm)),
                Light3d::glow(4).lumens(55),
            ));
        }
    }
    let steel = Material::metal(Color::rgb(0.3, 0.31, 0.33)).roughness(0.4);
    let post = Model::cylinder(0.05, 1.25).standing().material(steel);
    entities.spawn((Transform3d::at(-1, 0, 2.6), post));
    entities.spawn((
        Transform3d::at(-1, 1.35, 2.4),
        Model::cuboid(0.09, 0.14, 0.7).material(steel),
        Gun { shots: 0 },
    ));
    entities.spawn((
        Transform3d::at(0, 0.6, -2.4),
        Model::cuboid(1.2, 1.2, 1.2).material(TIMBER),
        Collider3d::cuboid(1.2, 1.2, 1.2).on(SOLID),
        Crate,
    ));
}

/// Slide the crate to and fro past the gun.
pub fn slide(mut crates: Query<'_, &mut Transform3d, With<Crate>>, tick: Tick) {
    let turn = Angle::turns(tick.in_scene().num() / 6);
    for at in &mut crates {
        at.position.x = turn.sin() * 2;
        at.rotation = Rot3::about_y(Angle::degrees(turn.sin() * 25));
    }
}

/// Aim over the wall in rows, and shoot.
pub fn shoot(
    space: Space3d<'_>,
    mut guns: Query<'_, (Entity, &mut Transform3d, &mut Gun)>,
    mut shots: Emit<'_, Shot>,
) {
    for (me, at, gun) in &mut guns {
        let (column, row) = (gun.shots * 5 % 11 - 5, gun.shots * 3 % 5);
        gun.shots += 1;
        let way = vec3(num(0.45) * column, num(0.45) + num(0.4) * row, -4) - at.position;
        at.face(way);
        let from = at.position + way.normalized_or_zero() * num(0.4);
        let far = at.position + way * 2;
        let hit = space.ray(from, far).on(SOLID).first_hit();
        shots.send(Shot {
            gun: me,
            to: hit.as_ref().map_or(far, |hit| hit.point),
            wall: hit.as_ref().map(|hit| hit.normal),
            hit: hit.and_then(|hit| hit.entity),
        });
    }
}

/// Bumpy ground, a hut with a chimney, the car and the first rocket.
pub fn build_track(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
    let bump = |at: i32, long: i32| Angle::turns(Num::from(at) / long).sin();
    let heights = (0..161)
        .map(|z| (0..161).map(move |x| (bump(x, 9) * bump(z, 7) + bump(x + z, 23)) * num(0.13)));
    let earth = Terrain::from_heights(heights, 1).material(Color::rgb(0.22, 0.2, 0.13));
    level.load(&earth, SOLID);
    let hut = Model::cuboid(3, 2.4, 2.6).standing().material(PLASTER);
    level.add(hut, Transform3d::at(-8.5, -0.1, -6.5), SOLID);
    let chimney = Model::cylinder(0.25, 1.6).standing().material(TIMBER);
    level.add(chimney, Transform3d::at(-8.5, 2.2, -6.5), SOLID);
    let paint = Material::matte(Color::rgb(0.7, 0.1, 0.08)).roughness(0.3);
    entities.spawn((
        Transform3d::at(6, 0, 0).rotated(Rot3::about_y(Angle::degrees(152))),
        Model::cuboid(1.7, 0.7, 3.6).standing().material(paint),
        Car,
    ));
    launch(&mut entities);
}

fn launch(entities: &mut Entities<'_>) {
    let shell = Material::metal(Color::rgb(0.75, 0.76, 0.8)).roughness(0.35);
    entities.spawn((
        Transform3d::at(-9, 1, 0),
        Model::cuboid(0.18, 0.18, 0.9).material(shell),
        Rocket { fuse: FUSE },
    ));
}

/// Slide round the circle with the nose turned in, on the ground as it is.
pub fn drive(level: Level3d<'_>, mut cars: Query<'_, &mut Transform3d, With<Car>>, tick: Tick) {
    let turn = Angle::turns(tick.in_scene().num() / 9);
    for at in &mut cars {
        let ground = |x: Num, z: Num| level.ground_height(x, z).unwrap_or(Num::ZERO);
        let (x, z) = (turn.cos() * 6, turn.sin() * num(5.0));
        let nose = turn + Angle::degrees(28);
        let ahead = vec3(-nose.sin(), 0, nose.cos());
        let [front, back] = [1, -1].map(|way| {
            let end = ahead * (num(1.3) * way);
            ground(x + end.x, z + end.z)
        });
        at.position = vec3(x, (front + back) / 2 + num(0.12), z);
        at.face(ahead + Vec3::UP * ((front - back) / num(2.6)));
    }
}

/// Fly along a corkscrew. One whose fuse is out bursts, and the next starts.
pub fn fly(
    mut rockets: Query<'_, (Entity, &mut Transform3d, &mut Rocket)>,
    mut bursts: Emit<'_, Burst>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (me, at, rocket) in &mut rockets {
        let place = |left: Num| {
            let gone = FUSE - left;
            let turn = Angle::turns(gone * num(0.8));
            vec3(
                gone * num(4.4) - 9,
                num(4.2) + turn.sin() * num(1.1),
                turn.cos() * num(1.1) - 2,
            )
        };
        rocket.fuse -= tick.dt();
        let next = place(rocket.fuse);
        at.face(place(rocket.fuse - num(0.05)) - next);
        at.position = next;
        if rocket.fuse <= Num::ZERO {
            bursts.send(Burst { rocket: me });
            entities.despawn(me);
            launch(&mut entities);
        }
    }
}
