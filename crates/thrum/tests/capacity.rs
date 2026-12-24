//! What a tick, a query, a digest and a step of bodies look at follows what a game holds near them
//! and what changed, and not the room it declared or how much there is. Counts, because a time
//! would say how busy the machine is. A build without debug assertions leaves queries uncounted.

use thrum::{TestGame, prelude::*};

const HEROES: Layer = Layer::new("heroes");
const FOES: Layer = Layer::new("foes");
const SCENERY: Layer = Layer::new("scenery");

#[derive(Component)]
struct Hero;
#[derive(Component)]
struct Foe(u32);
#[derive(Component)]
struct Shot(TickNumber);
#[derive(Component)]
struct Scenery;
#[derive(Resource)]
struct Count(u32);

fn standing(index: u32) -> Transform2d {
    Transform2d::at(index % 100 * 2, index / 100 * 2)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn enter(count: Res<'_, Count>, mut entities: Entities<'_>) {
    let hero = Collider2d::circle(0.4).on(HEROES);
    entities.spawn((Hero, Transform2d::at(-3, -3), hero));
    for index in 1..count.0 {
        if index % 3 == 0 {
            let body = Collider2d::circle(0.3).on(FOES);
            entities.spawn((Foe(0), standing(index), body));
        } else {
            let body = Collider2d::rect(1, 1).on(SCENERY);
            entities.spawn((Scenery, standing(index), body));
        }
    }
}

fn walk(mut heroes: Query<'_, &mut Transform2d, With<Hero>>, tick: Tick) {
    for at in &mut heroes {
        at.position.x += tick.dt();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn look(heroes: Query<'_, &Transform2d, With<Hero>>, space: Space2d<'_>) {
    for at in &heroes {
        let _seen = space.within(at.position, 3).on(FOES).count();
        let _then = space.at_tick_start().nearest(at.position).first();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn shoot(heroes: Query<'_, &Transform2d, With<Hero>>, mut entities: Entities<'_>, tick: Tick) {
    if !tick.every(seconds(0.1)) {
        return;
    }
    for at in &heroes {
        entities.spawn((Shot(tick.after(seconds(0.5))), *at));
    }
}

fn fly(
    mut shots: Query<'_, (Entity, &Shot, &mut Transform2d)>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (shot, life, at) in &mut shots {
        at.position.y += 1;
        if tick.number() >= life.0 {
            entities.despawn(shot);
        }
    }
}

fn age(mut foes: Query<'_, &mut Foe>) {
    for foe in &mut foes {
        foe.0 += 1;
    }
}

fn game(
    entities: u32,
    capacity: u32,
    rules: impl Fn(&mut Scene) + Send + Sync + 'static,
) -> TestGame {
    let mut game = Game::new("Capacity")
        .component::<Scenery>()
        .component::<Foe>()
        .max_entities(capacity)
        .resource(Count(entities))
        .scene(move |scene: &mut Scene| {
            scene.space2d(Space2d::cells(2));
            scene.on_enter(enter);
            rules(scene);
        })
        .test()
        .expect("the game");
    game.step_ticks(4).expect("the first ticks");
    game
}

/// What was looked at in each of a few ticks, with a digest after each or without.
fn looked(game: &mut TestGame, digest: bool) -> Vec<u64> {
    (0..12)
        .map(|_| {
            let before = game.things_looked_at();
            game.step().expect("a tick");
            if digest {
                let _ = game.digest();
            }
            game.things_looked_at() - before
        })
        .collect()
}

#[test]
fn a_game_looks_at_as_much_with_room_for_many_as_with_room_for_few() {
    let of = |capacity| {
        let mut game = game(300, capacity, |scene| {
            scene.rules((walk, look, shoot, look, fly, age));
        });
        looked(&mut game, true)
    };
    let few = of(1_000);
    assert_eq!(few, of(16_000));
    assert!(few.iter().all(|&slots| slots < 20 * 300), "{few:?}");
}

/// Needs to know where everything stands, and asks about none of it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn stand(space: Space2d<'_>) {
    std::hint::black_box(&space);
}

#[test]
fn a_still_world_looks_at_what_moves() {
    let mut game = game(3_000, 3_200, |scene| {
        scene.rules((walk, stand, stand, stand, stand));
    });
    let slots = looked(&mut game, false);
    assert!(slots.iter().all(|&slots| slots < 16), "{slots:?}");
    // One mover is never worth a new grid of the layers that stand still.
    assert_eq!(game.space_layer_builds(SCENERY), 1);
    assert_eq!(game.space_layer_builds(FOES), 1);
}

/// One kind of question a tick, each asked once about the crowd.
const ASKED: [&str; 12] = [
    "within",
    "nearest within",
    "nearest",
    "in a rectangle",
    "ray",
    "sweep of a circle",
    "motion sweep",
    "within, at the tick's start",
    "nearest within, at the tick's start",
    "nearest, at the tick's start",
    "ray, at the tick's start",
    "a character's move",
];

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn ask(heroes: Query<'_, Entity, With<Hero>>, space: Space2d<'_>, mut asked: ResMut<'_, Count>) {
    let (at, to) = (vec2(100, 30), vec2(106, 31));
    let then = space.at_tick_start();
    let hero = heroes.iter().next().expect("the hero");
    let question = asked.0 % 12;
    asked.0 += 1;
    let found = match question {
        0 => space.within(at, 3).any(),
        1 => space.nearest(at).within(4).any(),
        2 => space.nearest(at).any(),
        3 => space.in_rect(Rect::centered(at, 5, 5)).any(),
        4 => space.ray(at, to).first_hit().is_some(),
        5 => space.sweep_circle(at, to, 1).first_hit().is_some(),
        6 => space.motion_of(hero).sweep().first_hit().is_some(),
        7 => then.within(at, 3).any(),
        8 => then.nearest(at).within(4).any(),
        9 => then.nearest(at).any(),
        10 => then.ray(at, to).first_hit().is_some(),
        _ => {
            let shape = Collider2d::circle(0.5);
            space.move_shape(at, &shape, to - at).on(SCENERY).blocked()
        }
    };
    std::hint::black_box(found);
}

#[test]
fn a_query_looks_at_the_colliders_near_it() {
    let mut game = game(3_000, 3_200, |scene| {
        scene.rules((walk, ask));
    });
    // The game has asked four of them since it began.
    game.step_ticks(8).expect("the rest of the first round");
    for (kind, looked) in ASKED.iter().zip(looked(&mut game, false)) {
        println!("{kind}: {looked}");
        assert!(looked < 100, "{kind} looked at {looked} of 3,000 colliders");
        // Finding where the hero has gone, now and at the tick's start, is two of them.
        assert!(looked > 2 || !cfg!(debug_assertions), "{kind} is counted");
    }
}

/// Five bodies fall on a floor of 1,200 solid pieces.
#[test]
fn a_step_looks_at_the_pieces_near_its_bodies() {
    let mut game = Game::new("Floor")
        .scene(|scene: &mut Scene| {
            scene.physics2d(Physics2d::gravity(vec2(0, -10)));
            scene.level_shapes(1_200);
            scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
                for index in 0..1_200 {
                    let at = vec2(index % 200, -(index / 200));
                    level.add_rect(Rect::centered(at, 1, 1), SCENERY);
                }
                for index in 0..5 {
                    let body = (Body2d::dynamic(), Collider2d::circle(0.4));
                    entities.spawn((Transform2d::at(index * 30 + 10, 2), body.0, body.1));
                }
            });
            scene.rules(physics::step);
        })
        .test()
        .expect("the game");
    game.step_ticks(4).expect("the first ticks");
    for _ in 0..10 {
        let looked = looked(&mut game, false);
        assert!(looked.iter().all(|&things| things < 100), "{looked:?}");
    }
}
