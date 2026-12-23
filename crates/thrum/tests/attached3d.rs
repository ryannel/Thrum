//! A thing attached to another goes where that goes in a 3D scene: its model, a lamp and a sound
//! on it and what a frame function reads, on a parent that moves, turns, grows, jumps, is dressed
//! by a frame function or is swapped for another.

#![expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
use std::cell::Cell;

use thrum::{TestGame, prelude::*};

const HUM: SoundAsset = SoundAsset::new("attached/hum");
/// One tick is 0.125 s, so a picture halfway between two ticks is exact on the screen's clock.
const RATE: u32 = 8;

#[derive(Component)]
struct Cart;

/// What a cart does each tick.
#[derive(Component)]
struct Drive {
    step: Vec3,
    spin: Angle,
    /// How many times its size it grows.
    grow: Num,
}

#[derive(Component)]
struct Lantern;

/// What the test's rule does in the next tick.
#[derive(Resource, Default)]
enum Order {
    #[default]
    Wait,
    TakeUp(Entity, Entity),
    PutDown(Entity),
    /// Let the first go and despawn the second.
    Outlive(Entity, Entity),
    Teleport(Entity, Vec3),
    Mount(Entity),
    /// Let every link of a chain go from the one before it, and hang that one on it.
    Reverse([Entity; 3]),
}

#[derive(Clone, Copy)]
struct Dress {
    offset: [f32; 3],
    turn: f32,
    scale: [f32; 3],
    hide: bool,
}

const PLAIN: Dress = Dress {
    offset: [0.0; 3],
    turn: 0.0,
    scale: [1.0; 3],
    hide: false,
};

thread_local! {
    /// What the frame function does to every cart in the next picture.
    static DRESS: Cell<Option<Dress>> = const { Cell::new(None) };
    /// The lantern's pose as the frame function after it read it.
    static READ: Cell<Option<Pose3d>> = const { Cell::new(None) };
}

fn drive(mut carts: Query<'_, (&mut Transform3d, &Drive)>) {
    for (at, drive) in &mut carts {
        at.position += drive.step;
        at.turn_y(drive.spin);
        at.scale = at.scale * drive.grow;
    }
}

fn obey(
    mut order: ResMut<'_, Order>,
    mut poses: Query<'_, &mut Transform3d>,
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
            let part = entities.spawn((Transform3d::ORIGIN, Model::sphere(0.1)));
            let top = Transform3d::at(0, 1, 0);
            entities.attach(part).to(owner).keep_local(top);
        }
    }
}

fn dress(carts: Query<'_, Entity, With<Cart>>, mut shown: Shown<'_, Model>) {
    let Some(dress) = DRESS.get() else { return };
    for cart in &carts {
        let mut cart = shown.of(cart);
        cart.offset(dress.offset);
        cart.turn_y(dress.turn);
        let [x, y, z] = dress.scale;
        cart.scale_xyz(x, y, z);
        if dress.hide {
            cart.hide();
        }
    }
}

fn read(lanterns: Query<'_, &Pose3d, With<Lantern>>) {
    READ.set(lanterns.iter().next().copied());
}

fn yard() -> TestGame {
    DRESS.set(None);
    READ.set(None);
    Game::new("Yard")
        .tick_rate(RATE)
        .resource(Order::default())
        .component::<Drive>()
        .component::<Cart>()
        .component::<Lantern>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 4.0, 20.0], [0.0; 3]));
            scene.rules((drive, obey));
            scene.each_frame(dress);
            scene.each_frame(read);
        })
        .test()
        .expect("the game starts")
}

/// A cart with a lantern that hums, one metre to its side and shining ahead of it.
fn cart(game: &mut TestGame, at: Transform3d) -> Result<(Entity, Entity)> {
    game.run(move |mut entities: Entities<'_>| {
        let cart = entities.spawn((at, Cart, Model::cuboid(1, 1, 1)));
        let lantern = entities.spawn((
            Transform3d::ORIGIN,
            Model::sphere(0.1),
            Light3d::cone(Color::WHITE, 9, Angle::degrees(60)).lumens(500),
            Sound::looping(HUM),
            Lantern,
        ));
        let side = Transform3d::at(1, 0, 0);
        entities.attach(lantern).to(cart).keep_local(side);
        (cart, lantern)
    })
}

fn drives(game: &mut TestGame, cart: Entity, step: Vec3, spin: i32, grow: Num) -> Result {
    let spin = Angle::degrees(spin);
    game.run(move |mut entities: Entities<'_>| {
        entities.insert(cart, Drive { step, spin, grow });
    })
}

/// Step one tick and draw a picture `alpha` of the way to it.
fn picture(game: &mut TestGame, alpha: f64) -> Result {
    game.step()?;
    game.screen().advance(seconds(alpha / f64::from(RATE)))
}

fn shown(game: &mut TestGame, entity: Entity) -> Pose3d {
    game.screen().model_pose(entity).expect("a drawn model")
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

/// Where a thing at `local` stands on a parent drawn at `pose`.
fn on(pose: Pose3d, local: Vec3) -> [f32; 3] {
    let away = pose.rotation.rotate(local).f32();
    std::array::from_fn(|axis| pose.position[axis] + away[axis] * pose.scale)
}

/// The place a rule reads for an entity, through every parent.
fn world(game: &mut TestGame, entity: Entity) -> Transform3d {
    game.run(move |family: Family<'_>| family.world3d(entity))
        .expect("a place")
}

/// The lantern's model, its lamp, its hum and what a frame function reads are all here.
fn all_at(game: &mut TestGame, lantern: Entity, place: [f32; 3]) {
    let model = shown(game, lantern);
    assert!(near(model.position, place), "{model:?} not at {place:?}");
    let lamp = game.screen().lights3d()[0];
    assert!(near(lamp.at, place), "{lamp:?} not at {place:?}");
    let hum = game.screen().sounding()[0].at3d.expect("a place");
    assert!(near(hum.f32(), place), "{hum:?} not at {place:?}");
    let read = READ.get().expect("read");
    assert!(near(read.position, place), "{read:?} not at {place:?}");
}

#[test]
fn a_lantern_its_lamp_and_its_hum_stay_on_the_cart_at_every_angle() -> Result {
    let mut game = yard();
    let (cart, lantern) = cart(&mut game, Transform3d::at(2, 1, 0))?;
    drives(&mut game, cart, vec3(0.5, 0, -0.25), 35, num(1.05))?;
    for tick in 0..24 {
        picture(&mut game, [0.25, 0.5, 0.75, 1.0][tick % 4])?;
        let hull = shown(&mut game, cart);
        all_at(&mut game, lantern, on(hull, vec3(1, 0, 0)));
        let lamp = game.screen().lights3d()[0];
        let ahead = hull.rotation.rotate(vec3(0, 0, -1)).f32();
        assert!(near(lamp.toward.expect("a cone"), ahead), "{lamp:?}");
        let grown = shown(&mut game, lantern).scale;
        assert!((grown - hull.scale).abs() < 1e-3, "{grown} on {hull:?}");
    }
    // A rule and the picture at a tick's end agree.
    let ruled = world(&mut game, lantern).position.f32();
    assert!(near(shown(&mut game, lantern).position, ruled));
    Ok(())
}

#[test]
fn a_lantern_follows_a_cart_a_frame_function_moves_turns_stretches_or_hides() -> Result {
    let mut game = yard();
    let (_, lantern) = cart(&mut game, Transform3d::at(3, 1, 0))?;
    // Its side is away from the camera now, and three times as far.
    DRESS.set(Some(Dress {
        offset: [0.0, 2.0, 0.0],
        turn: std::f32::consts::FRAC_PI_2,
        scale: [3.0, 1.0, 1.0],
        ..PLAIN
    }));
    picture(&mut game, 0.5)?;
    all_at(&mut game, lantern, [3.0, 3.0, -3.0]);
    // The world has not moved.
    let ruled = world(&mut game, lantern).position.f32();
    assert!(near(ruled, [4.0, 1.0, 0.0]));

    let hidden = Dress {
        hide: true,
        ..PLAIN
    };
    DRESS.set(Some(hidden));
    picture(&mut game, 0.5)?;
    let mut screen = game.screen();
    assert!(screen.model_look(lantern).expect("a lantern").hidden);
    assert_eq!(screen.lights3d(), []);
    // Hiding is for the eye alone.
    assert_eq!(screen.sounding().len(), 1);
    DRESS.set(None);
    picture(&mut game, 0.5)?;
    all_at(&mut game, lantern, [4.0, 1.0, 0.0]);
    Ok(())
}

#[test]
fn a_part_jumps_with_any_ancestor_that_jumps_in_3d() -> Result {
    let mut game = yard();
    let (cart, lantern) = cart(&mut game, Transform3d::ORIGIN)?;
    let moth = game.spawn((Transform3d::ORIGIN, Model::sphere(0.05)))?;
    game.run(move |mut entities: Entities<'_>| {
        let above = Transform3d::at(0, 1, 0);
        entities.attach(moth).to(lantern).keep_local(above);
    })?;
    picture(&mut game, 1.0)?;
    game.set_resource(Order::Teleport(cart, vec3(20, 0, 0)))?;
    picture(&mut game, 0.5)?;
    assert!(near(shown(&mut game, moth).position, [21.0, 1.0, 0.0]));
    all_at(&mut game, lantern, [21.0, 0.0, 0.0]);
    assert!(READ.get().expect("read").cut);
    picture(&mut game, 0.5)?;
    assert!(!READ.get().expect("read").cut);
    Ok(())
}

/// Attached and let go where it is, a thing does not move on the screen, though the cart it was
/// on goes on, is gone, or was the last thing that had anything on it.
#[test]
fn a_thing_taken_up_or_let_go_in_place_stays_still_in_3d() -> Result {
    let mut game = yard();
    let at = Transform3d::at(5, 1, 5).turned_y(Angle::degrees(70));
    let (cart, lantern) = cart(&mut game, at.scaled(3))?;
    let start = Transform3d::at(-4, 2, 1).turned_y(Angle::degrees(30));
    let crate_ = game.spawn((start, Model::cuboid(1, 1, 1)))?;
    let still = |game: &mut TestGame, order: Order| -> Result {
        game.set_resource(order)?;
        picture(game, 0.25)?;
        let pose = shown(game, crate_);
        assert!(near(pose.position, [-4.0, 2.0, 1.0]), "{pose:?}");
        let ahead = |turn: Rot3| turn.rotate(vec3(0, 0, -1)).f32();
        assert!(
            near(ahead(pose.rotation), ahead(start.rotation)),
            "{pose:?}"
        );
        assert!((pose.scale - 1.0).abs() < 1e-3, "{pose:?}");
        Ok(())
    };
    still(&mut game, Order::Wait)?;
    still(&mut game, Order::TakeUp(crate_, lantern))?;
    still(&mut game, Order::Wait)?;
    still(&mut game, Order::PutDown(crate_))?;
    still(&mut game, Order::Wait)?;
    still(&mut game, Order::TakeUp(crate_, cart))?;
    // Nothing is on anything after this.
    game.set_resource(Order::PutDown(lantern))?;
    picture(&mut game, 1.0)?;
    still(&mut game, Order::Outlive(crate_, cart))?;
    still(&mut game, Order::Wait)?;
    still(&mut game, Order::Wait)
}

#[test]
fn parts_and_what_they_hang_from_can_change_places_in_one_tick_in_3d() -> Result {
    let mut game = yard();
    let at = Transform3d::at(3, 1, 3).turned_y(Angle::degrees(30));
    let (cart, lantern) = cart(&mut game, at)?;
    let moth = game.spawn((Transform3d::ORIGIN, Model::sphere(0.05)))?;
    game.run(move |mut entities: Entities<'_>| {
        let above = Transform3d::at(0, 1, 0);
        entities.attach(moth).to(lantern).keep_local(above);
    })?;
    picture(&mut game, 1.0)?;
    let places = [cart, lantern, moth].map(|entity| (entity, shown(&mut game, entity)));
    for order in [
        Order::Reverse([cart, lantern, moth]),
        Order::Wait,
        Order::Reverse([moth, lantern, cart]),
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
        }
        all_at(&mut game, lantern, places[1].1.position);
    }
    Ok(())
}

#[test]
fn a_part_mounted_on_a_moving_thing_starts_on_it_in_3d() -> Result {
    let mut game = yard();
    let (cart, _) = cart(&mut game, Transform3d::ORIGIN)?;
    drives(&mut game, cart, vec3(4, 0, 0), 0, Num::ONE)?;
    picture(&mut game, 1.0)?;
    game.set_resource(Order::Mount(cart))?;
    picture(&mut game, 0.25)?;
    assert!(near(shown(&mut game, cart).position, [5.0, 0.0, 0.0]));
    let mounted = game
        .run(move |family: Family<'_>| family.children(cart).last())?
        .unwrap();
    assert!(near(shown(&mut game, mounted).position, [5.0, 1.0, 0.0]));
    Ok(())
}
