//! A thing attached to another thing goes where that thing goes, in what a screen shows and what
//! it plays: the book's tank and its turret, and a lamp, a sound, a camera and a drawing on a part.

use std::{cell::Cell, f32::consts::PI};

use thrum::{TestGame, prelude::*};

const HULL: SpriteAsset = SpriteAsset::new("attached/hull");
const PART: SpriteAsset = SpriteAsset::new("attached/part");
const HUM: SoundAsset = SoundAsset::new("attached/hum");
/// One tick is 0.125 s, so a picture halfway between two ticks is exact on the screen's clock.
const RATE: u32 = 8;

#[derive(Component)]
struct Tank;

/// What a tank does each tick.
#[derive(Component)]
struct Drive {
    step: Vec2,
    spin: Angle,
}

/// What the test's rule does in the next tick.
#[derive(Resource, Default)]
enum Order {
    #[default]
    Wait,
    TakeUp(Entity, Entity),
    PutDown(Entity),
    /// Let the first go and despawn the second.
    Outlive(Entity, Entity),
    Teleport(Entity, Vec2),
    Mount(Entity),
    /// Let every link of a chain go from the one before it, and hang that one on it.
    Reverse([Entity; 3]),
}

#[derive(Clone, Copy, Default)]
struct Dress {
    offset: [f32; 2],
    turn: f32,
    scale: [f32; 2],
    hide: bool,
}

thread_local! {
    /// What the frame function does to every tank in the next picture.
    static DRESS: Cell<Option<Dress>> = const { Cell::new(None) };
    /// The turret's pose as the frame function after it read it.
    static READ: Cell<Option<Pose2d>> = const { Cell::new(None) };
}

fn drive(mut tanks: Query<'_, (&mut Transform2d, &Drive)>) {
    for (at, drive) in &mut tanks {
        at.position += drive.step;
        at.turn += drive.spin;
    }
}

fn obey(
    mut order: ResMut<'_, Order>,
    mut poses: Query<'_, &mut Transform2d>,
    mut entities: Entities<'_>,
) {
    match std::mem::take(&mut *order) {
        Order::Wait => {}
        Order::TakeUp(thing, hand) => entities.attach(thing).to(hand).keep_world(),
        Order::PutDown(thing) => entities.detach(thing).keep_world(),
        Order::Outlive(thing, owner) => {
            entities.detach(thing).keep_world();
            entities.despawn(owner);
        }
        Order::Teleport(thing, to) => {
            if let Some(at) = poses.get_mut(thing) {
                at.teleport(to);
            }
        }
        Order::Reverse(chain) => {
            for links in chain.windows(2) {
                entities.detach(links[1]).keep_world();
            }
            for links in chain.windows(2) {
                entities.attach(links[0]).to(links[1]).keep_world();
            }
        }
        Order::Mount(owner) => {
            let part = entities.spawn((Transform2d::at(0, 1), Sprite::new(PART)));
            entities
                .attach(part)
                .to(owner)
                .keep_local(Transform2d::at(0, 1));
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn dress(tanks: Query<'_, Entity, With<Tank>>, mut shown: Shown<'_, Sprite>) {
    let Some(dress) = DRESS.get() else { return };
    for tank in &tanks {
        let mut tank = shown.of(tank);
        tank.offset(dress.offset);
        tank.turn(dress.turn);
        tank.scale_xy(dress.scale[0], dress.scale[1]);
        if dress.hide {
            tank.hide();
        }
    }
}

#[derive(Component)]
struct Barrel;

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn read(barrels: Query<'_, &Pose2d, With<Barrel>>) {
    READ.set(barrels.iter().next().copied());
}

/// Spawn the book's tank, whose turret stands half a unit ahead of its middle, and give both.
/// A `prefabs!` block would bind every game of this binary, so the two are attached here.
fn tank(game: &mut TestGame, at: Transform2d) -> Result<(Entity, Entity)> {
    game.run(move |mut entities: Entities<'_>| {
        let tank = entities.spawn((at, Tank, Sprite::new(HULL)));
        let turret = entities.spawn((
            Transform2d::ORIGIN,
            Sprite::new(PART),
            Light2d::point(Color::WHITE, 4),
            Sound::looping(HUM),
            Barrel,
        ));
        let mount = Transform2d::at(0, 0.5).turned(Angle::degrees(20));
        entities.attach(turret).to(tank).keep_local(mount);
        (tank, turret)
    })
}

fn yard() -> TestGame {
    DRESS.set(None);
    READ.set(None);
    Game::new("Yard")
        .tick_rate(RATE)
        .resource(Order::default())
        .component::<Drive>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(64.0, 32.0));
            scene.lighting(Lighting2d::ambient(Color::NIGHT));
            scene.rules((drive, obey));
            scene.each_frame(dress);
            scene.each_frame(read);
        })
        .test()
        .expect("the game starts")
}

/// Step one tick and draw a picture `alpha` of the way to it.
fn picture(game: &mut TestGame, alpha: f64) -> Result {
    game.step()?;
    game.screen().advance(seconds(alpha / f64::from(RATE)))
}

fn shown(game: &mut TestGame, entity: Entity) -> Pose2d {
    game.screen().sprite_pose(entity).expect("a drawn thing")
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02
}

fn same_turn(a: f32, b: f32) -> bool {
    ((a - b + PI).rem_euclid(2.0 * PI) - PI).abs() < 0.01
}

/// Where a thing at `local` stands on a parent drawn at `pose`.
fn on(pose: Pose2d, local: [f32; 2]) -> [f32; 2] {
    let (sin, cos) = pose.turn.sin_cos();
    let [x, y] = local.map(|axis| axis * pose.scale);
    [
        pose.position[0] + x * cos - y * sin,
        pose.position[1] + x * sin + y * cos,
    ]
}

/// The place a rule reads for an entity, through every parent.
fn world(game: &mut TestGame, entity: Entity) -> [f32; 2] {
    let at = game
        .run(move |family: Family<'_>| family.world2d(entity).position)
        .expect("a place");
    at.f32()
}

#[test]
fn a_turret_its_lamp_its_hum_and_its_drawing_stay_on_the_tank_at_every_angle() -> Result {
    let mut game = yard();
    let (tank, turret) = tank(&mut game, Transform2d::at(6, 4).scaled(2))?;
    game.run(move |mut entities: Entities<'_>| {
        entities.insert(
            tank,
            Drive {
                step: vec2(1.5, -0.5),
                spin: Angle::degrees(10),
            },
        );
    })?;
    for tick in 0..40 {
        picture(&mut game, [0.25, 0.5, 0.75, 1.0][tick % 4])?;
        let (hull, gun) = (shown(&mut game, tank), shown(&mut game, turret));
        let place = on(hull, [0.0, 0.5]);
        assert!(
            near(gun.position, place),
            "tick {tick}: {gun:?} on {hull:?}"
        );
        assert!(same_turn(gun.turn, hull.turn + 20_f32.to_radians()));
        assert!((gun.scale - 2.0).abs() < 1e-4);

        let screen = game.screen();
        let lamp = screen.lights()[0];
        assert!(near(lamp.at, place), "tick {tick}: {lamp:?}");
        let hum = game.screen().sounding()[0].at.unwrap();
        assert!(near(hum.f32(), place));
        assert!(near(READ.get().expect("read").position, place));
    }
    // A rule and the picture at a tick's end agree.
    let ruled = world(&mut game, turret);
    assert!(near(shown(&mut game, turret).position, ruled));
    Ok(())
}

/// The prefab lives in a fixture, because a `prefabs!` block binds every game of its binary.
#[test]
fn the_books_tank_prefab_is_drawn_with_its_turret_on_it() {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-body-prefabs"), &["tank"]);
    let text = String::from_utf8_lossy(&output.stdout);
    let places: Vec<f32> = text
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();
    let [x, y, part_x, part_y] = places[..] else {
        panic!("{text}")
    };
    assert!(near([x, y], [3.0, 1.0]), "{text}");
    assert!(near([part_x, part_y], [2.5, 1.0]), "{text}");
}

#[test]
fn a_part_follows_a_parent_a_frame_function_moves_turns_squashes_or_hides() -> Result {
    let mut game = yard();
    let (_, turret) = tank(&mut game, Transform2d::at(3, 1))?;
    DRESS.set(Some(Dress {
        offset: [2.0, 0.0],
        turn: PI / 2.0,
        scale: [1.0, 3.0],
        hide: false,
    }));
    picture(&mut game, 0.5)?;
    let gun = shown(&mut game, turret);
    // Up the hull is to the left now, and three times as long.
    assert!(near(gun.position, [3.5, 1.0]), "{gun:?}");
    assert!(near(game.screen().lights()[0].at, [3.5, 1.0]));
    assert!(near(READ.get().expect("read").position, [3.5, 1.0]));
    // The world has not moved.
    assert!(near(world(&mut game, turret), [3.0, 1.5]));

    DRESS.set(Some(Dress {
        scale: [2.0; 2],
        ..Dress::default()
    }));
    picture(&mut game, 0.5)?;
    let gun = shown(&mut game, turret);
    assert!(near(gun.position, [3.0, 2.0]) && (gun.scale - 2.0).abs() < 1e-4);
    assert!(same_turn(gun.turn, 20_f32.to_radians()));

    DRESS.set(Some(Dress {
        scale: [1.0; 2],
        hide: true,
        ..Dress::default()
    }));
    picture(&mut game, 0.5)?;
    assert!(game.screen().sprite_pose(turret).is_none());
    assert_eq!(game.screen().lights(), []);
    DRESS.set(None);
    picture(&mut game, 0.5)?;
    assert!(near(shown(&mut game, turret).position, [3.0, 1.5]));
    Ok(())
}

#[test]
fn a_part_jumps_with_any_ancestor_that_jumps() -> Result {
    let mut game = yard();
    let (tank, turret) = tank(&mut game, Transform2d::ORIGIN)?;
    let flag = game.spawn((Transform2d::at(1, 0), Sprite::new(PART)))?;
    game.run(move |mut entities: Entities<'_>| {
        entities
            .attach(flag)
            .to(turret)
            .keep_local(Transform2d::at(0, 1));
    })?;
    picture(&mut game, 1.0)?;
    game.set_resource(Order::Teleport(tank, vec2(20, 0)))?;
    picture(&mut game, 0.5)?;
    let place = world(&mut game, flag);
    assert!(place[0] > 15.0);
    assert!(near(shown(&mut game, flag).position, place));
    assert!(near(shown(&mut game, turret).position, [20.0, 0.5]));
    assert!(READ.get().expect("read").cut);
    picture(&mut game, 0.5)?;
    assert!(!READ.get().expect("read").cut);
    Ok(())
}

#[test]
fn a_thing_taken_up_or_let_go_in_place_stays_still_in_that_tick() -> Result {
    let mut game = yard();
    let at = Transform2d::at(5, 5).turned(Angle::degrees(70)).scaled(3);
    let (tank, turret) = tank(&mut game, at)?;
    let crate_ = game.spawn((
        Transform2d::at(-4, 2).turned(Angle::degrees(30)),
        Sprite::new(PART),
    ))?;
    let still = |game: &mut TestGame, order: Order, alpha: f64| -> Result {
        game.set_resource(order)?;
        picture(game, alpha)?;
        let pose = shown(game, crate_);
        assert!(near(pose.position, [-4.0, 2.0]), "{pose:?}");
        assert!(same_turn(pose.turn, 30_f32.to_radians()), "{pose:?}");
        assert!((pose.scale - 1.0).abs() < 1e-3, "{pose:?}");
        Ok(())
    };
    still(&mut game, Order::Wait, 1.0)?;
    still(&mut game, Order::TakeUp(crate_, turret), 0.25)?;
    still(&mut game, Order::Wait, 0.25)?;
    still(&mut game, Order::PutDown(crate_), 0.25)?;
    still(&mut game, Order::Wait, 0.25)?;
    // The hand it is let go from can be gone, or shown somewhere else than the world has it.
    still(&mut game, Order::TakeUp(crate_, tank), 0.25)?;
    still(&mut game, Order::Outlive(crate_, tank), 0.25)?;
    still(&mut game, Order::Wait, 0.25)
}

#[test]
fn parts_and_what_they_hang_from_can_change_places_in_one_tick() -> Result {
    let mut game = yard();
    let at = Transform2d::at(3, 3).turned(Angle::degrees(30));
    let (tank, turret) = tank(&mut game, at)?;
    let flag = game.spawn((Transform2d::ORIGIN, Sprite::new(PART)))?;
    game.run(move |mut entities: Entities<'_>| {
        let top = Transform2d::at(0, 1);
        entities.attach(flag).to(turret).keep_local(top);
    })?;
    picture(&mut game, 1.0)?;
    let places = [tank, turret, flag].map(|entity| (entity, shown(&mut game, entity)));
    for order in [
        Order::Reverse([tank, turret, flag]),
        Order::Wait,
        Order::Reverse([flag, turret, tank]),
        Order::Wait,
    ] {
        game.set_resource(order)?;
        picture(&mut game, 0.5)?;
        for (entity, before) in places {
            let pose = shown(&mut game, entity);
            assert!(
                near(pose.position, before.position),
                "{pose:?}, was {before:?}"
            );
            assert!(same_turn(pose.turn, before.turn), "{pose:?}");
        }
    }
    Ok(())
}

#[test]
fn a_part_mounted_on_a_moving_thing_starts_on_it() -> Result {
    let mut game = yard();
    let (tank, _) = tank(&mut game, Transform2d::ORIGIN)?;
    game.run(move |mut entities: Entities<'_>| {
        entities.insert(
            tank,
            Drive {
                step: vec2(4, 0),
                spin: Angle::degrees(0),
            },
        );
    })?;
    picture(&mut game, 1.0)?;
    game.set_resource(Order::Mount(tank))?;
    picture(&mut game, 0.25)?;
    let hull = shown(&mut game, tank);
    assert!(near(hull.position, [5.0, 0.0]));
    let mounted = game
        .run(move |family: Family<'_>| family.children(tank).last())?
        .unwrap();
    assert!(near(shown(&mut game, mounted).position, [5.0, 1.0]));
    Ok(())
}

#[derive(Component)]
struct Seat;

fn ride(mut cars: Query<'_, (&mut Transform2d, &mut Transform3d), Without<Seat>>) {
    for (flat, deep) in &mut cars {
        flat.position.x += num(4.0);
        deep.position.x += num(4.0);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn follow2d(seats: Query<'_, Entity, With<Seat>>, mut camera: Screen<'_, Camera2d>) {
    for seat in &seats {
        camera.rig().follow(seat);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn follow3d(seats: Query<'_, Entity, With<Seat>>, mut camera: Screen<'_, Camera3d>) {
    for seat in &seats {
        camera.rig().follow(seat);
    }
}

/// A car that goes 4 units a tick with a seat in it, halfway through its second tick.
fn seated(scene: impl Fn(&mut Scene) + Send + Sync + 'static) -> Result<TestGame> {
    let mut game = Game::new("Ride").tick_rate(RATE).scene(scene).test()?;
    let car = game.spawn((
        Transform2d::at(10, 0).turned(Angle::degrees(90)),
        Transform3d::at(10, 0, 0),
    ))?;
    let seat = game.spawn((Transform2d::at(3, 0), Transform3d::at(3, 0, 0), Seat))?;
    game.run(move |mut entities: Entities<'_>| {
        entities
            .attach(seat)
            .to(car)
            .keep_local(Transform2d::at(3, 0));
    })?;
    picture(&mut game, 1.0)?;
    picture(&mut game, 0.5)?;
    Ok(game)
}

#[test]
fn a_camera_follows_a_part_where_its_parents_take_it() -> Result {
    let mut flat = seated(|scene: &mut Scene| {
        scene.camera(Camera2d::exactly(16.0, 9.0).damping(seconds(0)));
        scene.rules(ride);
        scene.each_frame(follow2d);
    })?;
    let centre = flat.screen().camera2d().centre();
    assert!(near(centre, [16.0, 3.0]), "{centre:?}");

    let mut deep = seated(|scene: &mut Scene| {
        scene.camera(Camera3d::following_my_character());
        scene.rules(ride);
        scene.each_frame(follow3d);
    })?;
    let eye = deep.screen().camera3d().eye();
    assert!((eye[0] - 19.0).abs() < 0.02, "{eye:?}");
    Ok(())
}

/// A match whose heroes run ahead on their own screens, each with a hat.
#[cfg(feature = "multiplayer")]
mod played_together {
    use thrum::{MatchPose, RulesModule, prelude::*};

    #[derive(Actions)]
    struct Walk {
        #[bind(Keys::A_D)]
        x: Axis,
    }

    #[derive(Component)]
    struct Hero;

    mod rules {
        use super::{Hero, Walk};
        use thrum::prelude::*;

        pub(super) fn hero(joined: Joined) -> impl Spawn {
            (
                Transform2d::at(0, joined.player.index()),
                Sprite::new(crate::attached::HULL),
                Hero,
            )
        }

        /// Give each hero without one a hat.
        #[expect(
            clippy::needless_pass_by_value,
            reason = "the SDK lends rule parameters by value"
        )]
        pub(super) fn wear(
            heroes: Query<'_, Entity, With<Hero>>,
            family: Family<'_>,
            mut entities: Entities<'_>,
        ) {
            for hero in &heroes {
                if family.children(hero).count() == 0 {
                    let hat = (Transform2d::ORIGIN, Sprite::new(crate::attached::PART));
                    let hat = entities.spawn(hat);
                    let head = Transform2d::at(0, 1);
                    entities.attach(hat).to(hero).keep_local(head);
                }
            }
        }

        pub(super) fn walk(at: &mut Transform2d, walk: &Walk, tick: Tick) {
            at.position.x += *walk.x * 6 * tick.dt();
        }
    }

    fn game() -> Game {
        Game::new("Hats")
            .add(RulesModule::declared(
                module_path!(),
                "crate::attached::played_together::rules",
                Some("hat rules"),
                None,
                (None, None, "it", None),
            ))
            .multiplayer(Multiplayer::players(1..=2))
            .scene(|scene: &mut Scene| {
                scene.camera(Camera2d::exactly(16.0, 9.0));
                scene.players().spawn(rules::hero).control(rules::walk);
                scene.rules(rules::wear);
            })
    }

    #[test]
    fn a_hat_goes_ahead_with_the_hero_this_screen_predicts() -> Result {
        // With the hero alone in a crowd, and with all of a small world.
        for cost in [seconds(0.005), Seconds::ZERO] {
            goes_ahead(cost)?;
        }
        Ok(())
    }

    #[expect(clippy::unwrap_used, reason = "a test's helper")]
    fn goes_ahead(cost: Seconds) -> Result {
        let mut table = TestMatch::setup(game).tick_cost(cost).start_match()?;
        let guest = table.join(Link::delayed(seconds(0.1)))?;
        table.step_for(seconds(1))?;
        let peer = table.peer(guest);
        let hero = peer.my_character()?;
        let hat = peer
            .run(move |family: Family<'_>| family.children(hero).next())?
            .unwrap();
        peer.steer(Walk::X, 1);
        let mut ahead = 0.0_f32;
        for _ in 0..30 {
            table.step_for(seconds(1.0 / 60.0))?;
            let confirmed = table.host().get::<Transform2d>(hero)?.position.x.f32();
            let peer = table.peer(guest);
            peer.screen().picture(true)?;
            let shown = |peer: &mut thrum::TestGame, entity| {
                peer.screen().sprite_pose(entity).unwrap().position
            };
            let (body, worn) = (shown(peer, hero), shown(peer, hat));
            assert!(
                super::near(worn, [body[0], body[1] + 1.0]),
                "{worn:?} {body:?}"
            );
            let read = Pose2d::read(peer, hat)?.position;
            assert!(super::near(read, worn), "{read:?} {worn:?}");
            ahead = ahead.max(body[0] - confirmed);
        }
        assert!(ahead > 0.3, "the hero never ran ahead: {ahead}");
        Ok(())
    }
}
