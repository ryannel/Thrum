//! The yard's rules: how a walker moves, what it can ask about, and what the run has seen.

use thrum::{Moved3d, Surface, prelude::*};

use crate::yard::{self, GROUND, HALF, STOP};

/// The player's walk.
#[derive(Actions)]
pub struct Walk {
    /// Left and right.
    #[bind(Keys::A_D)]
    pub x: Axis,
}

const WALKERS: Layer = Layer::new("walkers");
const GRAVITY: Num = num(20.0);
const JUMP: Num = num(6.5);
/// How fast the walkers walk, in metres each second.
const SPEEDS: [Num; 6] = [num(0.5), num(1.4), num(2.5), num(4.0), num(7.0), num(11.0)];
const DECK_TOP: Num = num(2.4);
/// The width, height and depth of the deck.
const DECK: Vec3 = Vec3::lit(5.0, 0.4, 5.0);
/// How many ticks in a row a walker may stand still that has somewhere to go and nothing in its way.
const PATIENCE: u32 = 20;

/// How many walkers beside the player's.
#[derive(Resource)]
pub(crate) struct Crowd(pub(crate) u32);

/// A character: where it is going, how fast it falls, and what it stands on.
#[derive(Component)]
pub(crate) struct Walker {
    goal: Vec3,
    velocity: Vec3,
    speed: Num,
    fall: Num,
    stands: bool,
    /// The moving thing underfoot, which carries it.
    deck: Option<Entity>,
    /// Ticks in a row it has asked to walk, met no wall and hardly moved.
    still: u32,
    /// Whether it has kept its feet on a floor since it last stood at the height of the ground.
    came_up: bool,
    /// What it has seen, kept so that every answer is part of the world's digest.
    neighbours: u32,
    sight: Num,
    drop: Num,
}

impl Walker {
    fn new(speed: Num) -> Self {
        Self {
            goal: Vec3::ZERO,
            velocity: Vec3::ZERO,
            speed,
            fall: Num::ZERO,
            stands: false,
            deck: None,
            still: 0,
            came_up: false,
            neighbours: 0,
            sight: Num::ZERO,
            drop: Num::ZERO,
        }
    }
}

/// A deck that rises and sinks.
#[derive(Component)]
pub(crate) struct Lift {
    rising: bool,
}

/// The gate across the doorway while it is shut.
#[derive(Resource, Default)]
pub(crate) struct Gate(Option<LevelPiece>);

/// What the run has seen, kept in the world.
#[derive(Resource, Default)]
pub(crate) struct Run {
    pub(crate) floors: u32,
    pub(crate) walls: u32,
    pub(crate) ceilings: u32,
    pub(crate) climbs: u32,
    pub(crate) jumps: u32,
    pub(crate) carried: u32,
    pub(crate) hills: u32,
    pub(crate) high: u32,
    pub(crate) sheltered: u32,
    pub(crate) inside_room: u32,
    pub(crate) gate_moves: u32,
    /// Ticks a walker was stopped at a barrier.
    pub(crate) barred: u32,
    /// Ticks a walker spent inside something solid or the deck, or under the ground.
    pub(crate) sunk: u32,
    /// Times a walker stood still on open ground with somewhere to go.
    pub(crate) stuck: u32,
    /// Ticks a walker stood on a barrier that it had come up onto without a jump.
    pub(crate) overstepped: u32,
}

/// How tall each shape that walks is.
const HEIGHTS: [Num; 4] = [num(1.8), num(1.1), num(1.6), num(0.8)];

/// The shapes that walk: a person, a child, a crate and a ball, each standing at its feet.
fn shape(index: u32) -> Collider3d {
    let tall = HEIGHTS[index as usize % 4];
    match index % 4 {
        0 => Collider3d::capsule(0.35, tall),
        1 => Collider3d::capsule(0.25, tall),
        2 => Collider3d::cuboid(0.6, tall, 0.6),
        _ => Collider3d::sphere(0.4),
    }
    .standing()
    .on(WALKERS)
}

/// The same shape a hand's breadth smaller all round, which must never touch what is solid.
fn core(index: u32) -> Collider3d {
    match index % 4 {
        0 => Collider3d::capsule(0.3, 1.7),
        1 => Collider3d::capsule(0.2, 1.0),
        2 => Collider3d::cuboid(0.5, 1.5, 0.5),
        _ => Collider3d::sphere(0.35),
    }
    .standing()
    .offset(0, 0.05, 0)
}

#[derive(Component)]
pub(crate) struct Kind(u32);

fn walker(index: u32, at: Vec3) -> impl Spawn {
    let speed = SPEEDS[index as usize % SPEEDS.len()];
    (
        Transform3d::from(at),
        shape(index),
        Kind(index),
        Walker::new(speed),
    )
}

fn build(level: LevelMut3d<'_>) {
    yard::build(level);
}

/// Let the crowd fall into the yard from a grid high over all of it.
#[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
fn arrive(crowd: Res<'_, Crowd>, mut entities: Entities<'_>) {
    let mut side = 1;
    while side * side < crowd.0 {
        side += 1;
    }
    let apart = Num::from(2 * HALF - 2) / side;
    let place = |at: u32| apart * at + apart / 2 - HALF + 1;
    for index in 0..crowd.0 {
        let at = vec3(place(index % side), 6, place(index / side));
        entities.spawn(walker(index, at));
    }
    entities.spawn((
        Transform3d::at(8, 0.2, 2),
        Collider3d::cuboid(DECK.x, DECK.y, DECK.z).on(GROUND),
        Lift { rising: true },
    ));
}

fn newcomer(joined: Joined) -> impl Spawn + use<> {
    walker(0, vec3(Num::from(joined.player.index()) * 2 + 6, 1, 2))
}

fn steer(walker: &mut Walker, walk: &Walk) {
    walker.goal = vec3(walk.x * 8 + 8, 0, 2);
}

/// Raise and lower the deck. It waits rather than come down on someone.
#[expect(clippy::needless_pass_by_value, reason = "rules take a Query by value")]
fn raise(
    mut lifts: Query<'_, (&mut Transform3d, &mut Lift), Without<Walker>>,
    walkers: Query<'_, &Transform3d, With<Walker>>,
    tick: Tick,
) {
    for (at, lift) in &mut lifts {
        let beneath = |walker: &Transform3d| {
            walker.position.y < at.position.y && over_deck(walker.position, at.position, num(0.6))
        };
        if !lift.rising && walkers.iter().any(beneath) {
            continue;
        }
        let step = tick.dt() * if lift.rising { 1 } else { -1 };
        *at = at.moved(Vec3::UP * step);
        if at.position.y > DECK_TOP || at.position.y < num(0.2) {
            lift.rising = !lift.rising;
        }
    }
}

/// Whether a place is above or below a deck, or within `margin` of its sides.
fn over_deck(at: Vec3, deck: Vec3, margin: Num) -> bool {
    let way = at - deck;
    way.x.abs() < DECK.x / 2 + margin && way.z.abs() < DECK.z / 2 + margin
}

/// Open the doorway for a second in every two, and never shut it on someone.
fn tend_the_gate(
    mut level: LevelMut3d<'_>,
    space: Space3d<'_>,
    mut gate: ResMut<'_, Gate>,
    mut run: ResMut<'_, Run>,
) {
    let doorway = vec3(-10, 1, -16);
    if let Some(shut) = gate.0.take() {
        level.remove(shut);
    } else if space.within(doorway, 1).on(WALKERS).any() {
        return;
    } else {
        gate.0 = Some(level.add_box(doorway, vec3(0.2, 2.1, 1), GROUND));
    }
    run.gate_moves += 1;
}

/// Send whoever has arrived, or is stuck, somewhere else.
#[expect(clippy::needless_pass_by_value, reason = "rules take Random by value")]
fn choose(
    mut walkers: Query<'_, (Entity, &Transform3d, &mut Walker)>,
    level: Level3d<'_>,
    rng: Random,
) {
    for (me, at, walker) in &mut walkers {
        let mut mine = rng.for_entity(me);
        let way = walker.goal - at.position;
        let arrived = way.x.abs() < 1 && way.z.abs() < 1;
        if walker.goal == Vec3::ZERO || arrived || mine.chance(num(0.004)) {
            let stops: Vec<_> = level.marks(STOP).collect();
            walker.goal = *mine.pick(&stops).expect("the yard has stops");
        }
        if walker.stands && mine.chance(num(0.01)) {
            walker.fall = JUMP;
            walker.stands = false;
        }
    }
}

/// Walk, fall, jump and ride, all of it one move.
fn walk(
    space: Space3d<'_>,
    mut walkers: Query<'_, (Entity, &mut Transform3d, &mut Walker, &Collider3d)>,
    mut run: ResMut<'_, Run>,
    tick: Tick,
) {
    for (me, at, walker, shape) in &mut walkers {
        let way = walker.goal - at.position;
        let way = vec3(way.x, 0, way.z).clamp_length(1);
        run.jumps += u32::from(walker.fall == JUMP);
        walker.fall -= GRAVITY * tick.dt();
        walker.velocity = way * walker.speed + Vec3::UP * walker.fall;
        let carried = walker
            .deck
            .map_or(Vec3::ZERO, |deck| space.motion_of(deck).delta());

        let step = walker.velocity * tick.dt() + carried;
        let moved = space
            .move_shape(at.position, shape, step)
            .except(me)
            .on((GROUND, WALKERS));

        walker.stands = moved.on_floor();
        walker.deck = moved.floor().and_then(|floor| floor.entity);
        walker.fall = moved.slide(Vec3::UP * walker.fall).y;
        run.floors += u32::from(moved.on_floor());
        run.ceilings += u32::from(moved.on_ceiling());
        run.walls += u32::from(moved.wall().is_some());
        run.carried += u32::from(carried != Vec3::ZERO && moved.on_floor());
        run.climbs += u32::from(moved.on_floor() && moved.position.y - at.position.y > num(0.2));
        note(&mut run, walker, way, &moved, at.position + carried);
        at.follow(&moved);
    }
}

/// Count what no walk may do: stand still on open ground, or come up onto a barrier.
fn note(run: &mut Run, walker: &mut Walker, way: Vec3, moved: &Moved3d, from: Vec3) {
    let floor = |hit: &Hit3d| hit.surface == Surface::Floor;
    let open = moved.on_floor() && moved.wall().is_none() && moved.contacts().iter().all(floor);
    let gone = moved.position - from;
    let asked = way.length() * walker.speed;
    let held = vec3(gone.x, 0, gone.z).length() * 60 < asked / 10;
    walker.still = if open && held && asked > num(0.1) {
        walker.still + 1
    } else {
        0
    };
    run.stuck += u32::from(walker.still == PATIENCE);

    let foot = moved.position.y;
    walker.came_up = moved.on_floor() && (walker.came_up || foot < num(0.05));
    if let Some(top) = yard::barrier_near(moved.position, num(0.0)) {
        run.overstepped += u32::from(walker.came_up && foot > top - num(0.05));
    }
    let beside = yard::barrier_near(moved.position, num(0.6)).is_some();
    run.barred += u32::from(beside && foot < num(0.05) && moved.wall().is_some());
}

/// Ask what is near, in sight and underfoot.
fn look(
    space: Space3d<'_>,
    level: Level3d<'_>,
    mut walkers: Query<'_, (Entity, &Transform3d, &mut Walker)>,
) {
    for (me, at, walker) in &mut walkers {
        let eye = at.position + Vec3::UP;
        let near = space.within(eye, 2).on(WALKERS).except(me);
        walker.neighbours += u32::try_from(near.count()).unwrap_or(u32::MAX);
        let ahead = vec3(walker.velocity.x, 0, walker.velocity.z).normalized_or_zero();
        let seen = space.ray(eye, eye + ahead * 12).on(GROUND).first_hit();
        walker.sight = seen.map_or(num(12.0), |hit| hit.fraction * 12);
        let ground = level.ground_height(at.position.x, at.position.z);
        walker.drop = ground.map_or(num(-1.0), |ground| at.position.y - ground);
    }
}

/// Count where the walkers have been, and any that is where it cannot be.
#[expect(clippy::needless_pass_by_value, reason = "rules take a Query by value")]
fn check(
    level: Level3d<'_>,
    walkers: Query<'_, (&Transform3d, &Kind)>,
    decks: Query<'_, &Transform3d, With<Lift>>,
    mut run: ResMut<'_, Run>,
) {
    for (at, kind) in &walkers {
        let place = at.position;
        let ground = level.ground_height(place.x, place.z).unwrap_or(num(-1.0));
        let hills = yard::in_the_hills(place);
        let under = place.y < num(-0.02) || (hills && place.y < ground - num(0.1));
        let within = level.touching(place, &core(kind.0)).on(GROUND).any();
        let in_deck = decks.iter().any(|deck| {
            let top = deck.position.y + DECK.y / 2;
            over_deck(place, deck.position, num(0.0))
                && place.y < top - num(0.02)
                && place.y + HEIGHTS[kind.0 as usize % 4] > top - DECK.y + num(0.02)
        });
        run.sunk += u32::from(under || within || in_deck);
        run.hills += u32::from(hills && place.y > num(1.0));
        run.high += u32::from(!hills && place.y > num(2.0));
        run.sheltered += u32::from(ground > place.y + 1);
        run.inside_room +=
            u32::from(place.x > -26 && place.x < -10 && place.z > -26 && place.z < -10);
    }
}

pub(crate) fn walk_the_course(scene: &mut Scene) {
    scene.level_shapes(128);
    scene.resource(Run::default());
    scene.resource(Gate::default());
    scene.on_enter((build, arrive));
    scene.players().spawn(newcomer).control(steer);
    scene.rules((
        raise,
        tend_the_gate.every(seconds(1)),
        choose,
        walk,
        look,
        check,
    ));
}
