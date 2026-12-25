//! Shapes of game whose cost should follow what they hold and what changed, not the room they
//! declared: a small game in a large world, a still world, a crowd asked about, many rules side
//! by side, and a level with bodies in it.
#![expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]

use std::{cell::RefCell, hint::black_box, time::Instant};

use serde_json::{Value, json};
use thrum::{TestGame, prelude::*};

const HEROES: Layer = Layer::new("heroes");
const FOES: Layer = Layer::new("foes");
const SHOTS: Layer = Layer::new("shots");
const SCENERY: Layer = Layer::new("scenery");

const WARMUP: u64 = 60;
const TICKS: usize = 600;

type Outcome = std::result::Result<String, Box<dyn std::error::Error>>;

#[derive(Component)]
struct Hero(Cooldown);
#[derive(Component)]
struct Foe;
#[derive(Component)]
struct Velocity(Vec2);
#[derive(Component)]
struct Shot(Timer);
#[derive(Component)]
struct Scenery;

macro_rules! parts {
    ($($name:ident $rule:ident $steps:literal),* $(,)?) => {
        $(
            #[derive(Component)]
            struct $name([Num; 4]);
            /// Medium work on one component of its own.
            fn $rule(mut rows: Query<'_, &mut $name>) {
                for part in &mut rows {
                    for step in 0..$steps {
                        let [a, b, c, d] = part.0;
                        part.0 = [b + Num::from(step) * num(0.01), c, d, (a * num(0.5) + b).clamp(-9, 9)];
                    }
                }
            }
        )*
    };
}
// Forty components, each worked by a rule of its own.
parts!(
    P00 r00 4, P01 r01 4, P02 r02 4, P03 r03 4, P04 r04 4, P05 r05 4, P06 r06 4, P07 r07 4,
    P08 r08 4, P09 r09 4, P10 r10 4, P11 r11 4, P12 r12 4, P13 r13 4, P14 r14 4, P15 r15 4,
    P16 r16 4, P17 r17 4, P18 r18 4, P19 r19 4, P20 r20 4, P21 r21 4, P22 r22 4, P23 r23 4,
    P24 r24 4, P25 r25 4, P26 r26 4, P27 r27 4, P28 r28 4, P29 r29 4, P30 r30 4, P31 r31 4,
    P32 r32 4, P33 r33 4, P34 r34 4, P35 r35 4, P36 r36 4, P37 r37 4, P38 r38 4, P39 r39 4,
);

#[derive(Resource)]
struct Count(u32);

fn grid(index: u32) -> Vec2 {
    vec2(
        Num::from(index % 100) * num(1.25) - num(62.0),
        Num::from(index / 100) * num(1.25) + num(4.0),
    )
}

fn standing(index: u32) -> Transform2d {
    let at = grid(index);
    Transform2d::at(at.x, at.y)
}

/// A small action game: some twenty component types, a few dozen rules, most of which ask space.
fn small(entities: u32, capacity: u32) -> Game {
    Game::new("Room")
        .component::<Scenery>()
        .max_entities(capacity)
        .resource(Count(entities))
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(2.0));
            scene.camera(Camera2d::fit(40.0, 24.0));
            scene.on_enter(|count: Res<'_, Count>, mut entities: Entities<'_>| {
                entities.spawn((
                    Hero(Cooldown::READY),
                    Transform2d::at(0, 0),
                    Collider2d::circle(0.4).on(HEROES),
                ));
                for index in 1..count.0 {
                    let at = standing(index);
                    if index % 3 == 0 {
                        entities.spawn((
                            Foe,
                            Velocity(Vec2::ZERO),
                            at,
                            Collider2d::circle(0.3).on(FOES),
                            P00([num(1.0); 4]),
                            P01([num(1.0); 4]),
                        ));
                    } else {
                        entities.spawn((
                            Scenery,
                            at,
                            Collider2d::rect(1, 1).on(SCENERY),
                            P02([num(1.0); 4]),
                        ));
                    }
                }
            });
            scene.rules((chase, chase_more, shoot, fly, strike, settle));
            scene.rules((
                watch::<0>, watch::<1>, watch::<2>, watch::<3>, watch::<4>, watch::<5>,
            ));
            scene.rules((r00, r01, r02, r03, r04));
            scene.rules((r05, r06, r07, r08, r09));
        })
}

fn chase(mut foes: Query<'_, (&Transform2d, &mut Velocity), With<Foe>>, space: Space2d<'_>) {
    for (at, velocity) in &mut foes {
        if let Some(hero) = space.nearest(at.position).on(HEROES).first() {
            velocity.0 = (hero.position - at.position).normalized_or_zero();
        }
    }
}

fn chase_more(
    mut foes: Query<'_, (Entity, &Transform2d, &mut Velocity), With<Foe>>,
    space: Space2d<'_>,
) {
    for (me, at, velocity) in &mut foes {
        for other in space.within(at.position, 1.0).on(FOES).except(me) {
            velocity.0 += (at.position - other.position) * num(0.2);
        }
    }
}

fn shoot(
    mut heroes: Query<'_, (&mut Hero, &Transform2d)>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (hero, at) in &mut heroes {
        if let Some(foe) = space.nearest(at.position).on(FOES).first()
            && hero.0.take(tick, seconds(0.1))
        {
            let aim = (foe.position - at.position).normalized_or_zero();
            entities.spawn((
                Shot(Timer::after(tick, seconds(0.5))),
                Velocity(aim * 12),
                Transform2d::at(at.position.x, at.position.y),
                Collider2d::circle(0.1).on(SHOTS),
            ));
        }
    }
}

fn fly(mut movers: Query<'_, (&mut Transform2d, &Velocity)>, tick: Tick) {
    for (at, velocity) in &mut movers {
        at.position += velocity.0 * tick.dt();
    }
}

fn strike(
    shots: Query<'_, (Entity, &Shot)>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (shot, life) in &shots {
        if space.motion_of(shot).sweep().on(FOES).first_hit().is_some() || life.0.finished(tick) {
            entities.despawn(shot);
        }
    }
}

fn settle(foes: Query<'_, (Entity, &Transform2d), With<Foe>>, space: Space2d<'_>) {
    for (me, at) in &foes {
        black_box(
            space
                .at_tick_start()
                .within(at.position, 1)
                .on(FOES)
                .except(me)
                .any(),
        );
    }
}

fn watch<const N: u32>(heroes: Query<'_, &Transform2d, With<Hero>>, space: Space2d<'_>) {
    for at in &heroes {
        black_box(space.within(at.position, 2 + N).any());
    }
}

fn start(game: Game) -> std::result::Result<TestGame, Box<dyn std::error::Error>> {
    let mut game = game.test()?;
    game.step_ticks(WARMUP)?;
    Ok(game)
}

fn time(
    game: &mut TestGame,
    ticks: usize,
) -> std::result::Result<[f64; 2], Box<dyn std::error::Error>> {
    let mut times = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let start = Instant::now();
        game.step()?;
        times.push(start.elapsed().as_secs_f64() * 1e6);
    }
    times.sort_unstable_by(f64::total_cmp);
    Ok([times[times.len() / 2], times[times.len() / 10]])
}

/// What a small game's tick, digest and entity count cost with this much room.
pub(super) fn room(entities: u32, capacity: u32) -> Outcome {
    let mut game = start(small(entities, capacity))?;
    let [tick, low] = time(&mut game, TICKS)?;
    let mut digests = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        game.step()?;
        let begin = Instant::now();
        black_box(game.digest());
        digests.push(begin.elapsed().as_secs_f64() * 1e6);
    }
    digests.sort_unstable_by(f64::total_cmp);
    let digest = digests[TICKS / 2];
    let begin = Instant::now();
    for _ in 0..200 {
        black_box(game.find::<With<Foe>>().len());
    }
    let count = begin.elapsed().as_secs_f64() * 1e6 / 200.0;
    Ok(
        json!({"shape": "room", "entities": entities, "capacity": capacity, "tick_us": tick,
        "tick_low_us": low, "digest_us": digest, "find_us": count,
        "digest": format!("{:016x}", game.digest())})
        .to_string(),
    )
}

/// What a world costs in which one of many entities moves.
pub(super) fn still(entities: u32) -> Outcome {
    let build = |rules: bool| {
        Game::new("Still")
            .component::<Hero>()
            .component::<Scenery>()
            .component::<P02>()
            .max_entities(entities + 16)
            .resource(Count(entities))
            .scene(move |scene: &mut Scene| {
                scene.space2d(Space2d::cells(2.0));
                scene.on_enter(|count: Res<'_, Count>, mut entities: Entities<'_>| {
                    entities.spawn((
                        Hero(Cooldown::READY),
                        Transform2d::at(0, 0),
                        Collider2d::circle(0.4).on(HEROES),
                    ));
                    for index in 1..count.0 {
                        entities.spawn((
                            Scenery,
                            standing(index),
                            Collider2d::rect(1, 1).on(SCENERY),
                            P02([num(1.0); 4]),
                        ));
                    }
                });
                if rules {
                    scene.rules((walk, watch::<0>, watch::<1>, watch::<2>, watch::<3>));
                }
            })
    };
    let mut quiet = start(build(false))?;
    let [quiet, quiet_low] = time(&mut quiet, TICKS)?;
    let mut game = start(build(true))?;
    let [tick, low] = time(&mut game, TICKS)?;
    Ok(json!({"shape": "still", "entities": entities, "nothing_us": quiet, "nothing_low_us": quiet_low,
        "one_moves_us": tick, "one_moves_low_us": low}).to_string())
}

fn walk(mut heroes: Query<'_, &mut Transform2d, With<Hero>>, tick: Tick) {
    for at in &mut heroes {
        at.position.x += tick.dt();
    }
}

thread_local! {
    static COSTS: RefCell<Vec<(u32, u64)>> = const { RefCell::new(Vec::new()) };
}

/// Nanoseconds of each kind of query, at this many colliders.
pub(super) fn queries(colliders: u32) -> Outcome {
    let mut game = start(
        Game::new("Queries")
            .component::<Foe>()
            .max_entities(colliders + 16)
            .resource(Count(colliders))
            .scene(|scene: &mut Scene| {
                scene.space2d(Space2d::cells(2.0));
                scene.on_enter(|count: Res<'_, Count>, mut entities: Entities<'_>| {
                    for index in 0..count.0 {
                        entities.spawn((Foe, standing(index), Collider2d::circle(0.4).on(FOES)));
                    }
                });
                scene.rules(ask);
            }),
    )?;
    let mut sums = [f64::MAX; ASKED.len()];
    for _ in 0..60 {
        game.step()?;
        for (kind, nanos) in COSTS.take() {
            let each = nanos as f64 / f64::from(ASKS);
            let sum = &mut sums[kind as usize];
            *sum = sum.min(each);
        }
    }
    let row: serde_json::Map<_, _> = ASKED
        .iter()
        .zip(sums)
        .map(|(name, ns)| (format!("{name}_ns"), json!(ns.round())))
        .collect();
    let mut row = Value::Object(row);
    row["shape"] = json!("queries");
    row["colliders"] = json!(colliders);
    Ok(row.to_string())
}

const ASKS: u32 = 100;
const ASKED: [&str; 9] = [
    "within",
    "nearest_within",
    "nearest",
    "start_within",
    "start_nearest",
    "start_nearest_within",
    "ray",
    "start_ray",
    "motion_sweep",
];

fn ask(foes: Query<'_, (Entity, &Transform2d)>, space: Space2d<'_>) {
    let points: Vec<_> = foes
        .iter()
        .step_by((foes.iter().count() / ASKS as usize).max(1))
        .take(ASKS as usize)
        .map(|(me, at)| (me, at.position))
        .collect();
    COSTS.with_borrow_mut(Vec::clear);
    let then = space.at_tick_start();
    let run = |kind: u32, query: &dyn Fn(Entity, Vec2)| {
        let begin = Instant::now();
        for &(me, at) in &points {
            query(me, at);
        }
        let nanos = u64::try_from(begin.elapsed().as_nanos()).unwrap_or(u64::MAX);
        COSTS.with_borrow_mut(|costs| costs.push((kind, nanos)));
    };
    run(0, &|_, at| {
        black_box(space.within(at, 2).count());
    });
    run(1, &|me, at| {
        black_box(space.nearest(at).within(4).except(me).first());
    });
    run(2, &|me, at| {
        black_box(space.nearest(at).except(me).first());
    });
    run(3, &|_, at| {
        black_box(then.within(at, 2).count());
    });
    run(4, &|me, at| {
        black_box(then.nearest(at).except(me).first());
    });
    run(5, &|me, at| {
        black_box(then.nearest(at).within(4).except(me).first());
    });
    run(6, &|_, at| {
        black_box(
            space
                .ray(at + vec2(0.6, 0.6), at + vec2(6, 0.6))
                .first_hit(),
        );
    });
    run(7, &|_, at| {
        black_box(then.ray(at + vec2(0.6, 0.6), at + vec2(6, 0.6)).first_hit());
    });
    run(8, &|me, _| {
        black_box(space.motion_of(me).sweep().first_hit());
    });
}

/// Movers with forty components of their own, each worked by its own rule. After each mover come
/// `between` entities that hold none of them.
pub(super) fn rules(movers: u32, between: u32) -> Outcome {
    let mut game = start(
        Game::new("Rules").component::<Scenery>().max_entities(movers * (1 + between) + 16).resource(Count(movers)).scene(move |scene: &mut Scene| {
            scene.on_enter(move |count: Res<'_, Count>, mut entities: Entities<'_>| {
                for index in 0..count.0 {
                    let v = [Num::from(index) * num(0.001); 4];
                    let mover = entities.spawn((standing(index), Velocity(vec2(1, 0))));
                    macro_rules! hold {
                        ($($part:ident)*) => { $(entities.insert(mover, $part(v));)* };
                    }
                    hold!(P00 P01 P02 P03 P04 P05 P06 P07 P08 P09 P10 P11 P12 P13 P14 P15 P16 P17 P18 P19);
                    hold!(P20 P21 P22 P23 P24 P25 P26 P27 P28 P29 P30 P31 P32 P33 P34 P35 P36 P37 P38 P39);
                    for _ in 0..between {
                        entities.spawn((Scenery, standing(index)));
                    }
                }
            });
            scene.rules((r00, r01, r02, r03, r04));
            scene.rules((r05, r06, r07, r08, r09));
            scene.rules((r10, r11, r12, r13, r14));
            scene.rules((r15, r16, r17, r18, r19));
            scene.rules((r20, r21, r22, r23, r24));
            scene.rules((r25, r26, r27, r28, r29));
            scene.rules((r30, r31, r32, r33, r34));
            scene.rules((r35, r36, r37, r38, r39));
            scene.rules(fly);
        }),
    )?;
    let [tick, low] = time(&mut game, 60)?;
    Ok(json!({"shape": "rules", "movers": movers, "between": between, "tick_us": tick, "tick_low_us": low,
        "digest": format!("{:016x}", game.digest())}).to_string())
}

/// Fifty bodies at rest or falling in a level of this many solid pieces.
pub(super) fn level(pieces: u32) -> Outcome {
    let mut game = start(
        Game::new("Level")
            .max_entities(256)
            .resource(Count(pieces))
            .scene(|scene: &mut Scene| {
                scene.physics2d(Physics2d::gravity(vec2(0, -9.8)));
                scene.level_shapes(4_096);
                scene.on_enter(
                    |count: Res<'_, Count>,
                     mut level: LevelMut2d<'_>,
                     mut entities: Entities<'_>| {
                        for index in 0..count.0 {
                            level.add_rect(
                                Rect::centered(grid(index) - vec2(0, 5), 1.25, 1),
                                SCENERY,
                            );
                        }
                        for index in 0..50 {
                            entities.spawn((
                                Body2d::dynamic(),
                                Transform2d::at(Num::from(index) * 2 - 50, 60),
                                Collider2d::circle(0.4),
                            ));
                        }
                    },
                );
                scene.rules(physics::step);
            }),
    )?;
    let [tick, low] = time(&mut game, 300)?;
    Ok(
        json!({"shape": "level", "pieces": pieces, "tick_us": tick, "tick_low_us": low,
        "digest": format!("{:016x}", game.digest())})
        .to_string(),
    )
}
