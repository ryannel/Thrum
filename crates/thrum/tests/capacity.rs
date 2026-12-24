//! What a tick, a query and a digest look at follows what a game holds and what changed, and not
//! the room it declared. Counts, because a time would say how busy the machine is.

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

/// The slots looked at in each of a few ticks, with a digest after each or without.
fn looked(game: &mut TestGame, digest: bool) -> Vec<u64> {
    (0..12)
        .map(|_| {
            let before = game.slots_looked_at();
            game.step().expect("a tick");
            if digest {
                let _ = game.digest();
            }
            game.slots_looked_at() - before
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

#[test]
fn a_still_world_looks_at_what_moves() {
    let mut game = game(3_000, 3_200, |scene| {
        scene.rules((walk, look, look, look, look));
    });
    let slots = looked(&mut game, false);
    assert!(slots.iter().all(|&slots| slots < 16), "{slots:?}");
    // One mover is never worth a new grid of the layers that stand still.
    assert_eq!(game.space_layer_builds(SCENERY), 1);
    assert_eq!(game.space_layer_builds(FOES), 1);
}
