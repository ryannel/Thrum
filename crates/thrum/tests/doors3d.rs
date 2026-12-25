//! Doors, and what walkers, players and things have to do with them, with no window.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");
/// As wide and as high as a leaf is.
const LEAF: [f32; 3] = [0.9, 2.1, 0.05];

/// Where a walker is sent, and whether he runs until he touches somebody.
#[derive(Component, Default)]
struct Sent(Option<Vec3>);
#[derive(Component)]
struct Hunts(Entity, Num);

/// What a test asks of the doors in the next tick.
#[derive(Resource, Default)]
struct Hands(List<(Entity, Asks), 4>);

#[derive(Data, Copy)]
enum Asks {
    Open(Vec3),
    Shut,
    Burst(Vec3),
    Lock,
    Unlock,
}

/// Everything that was heard at a door.
#[derive(Resource, Default)]
struct Heard(List<(DoorUse, Option<Entity>), 32>);

/// Somebody a player moves, and which way.
#[derive(Component, Default)]
struct Pushes(Vec3);

/// Where the walls of the scene stand, by their middle and size.
#[derive(Resource, Default)]
struct Walls(List<(Vec3, Vec3), 12>);

fn build(mut level: LevelMut3d<'_>, walls: Res<'_, Walls>) {
    for &(at, size) in walls.0.iter() {
        level.add_box(at, size, GROUND);
    }
}

fn orders(
    mut walkers: Query<'_, (&mut Walker3d, Option<&Sent>, Option<&Hunts>)>,
    mut doors: Doors3d<'_>,
    mut hands: ResMut<'_, Hands>,
) {
    for (walker, sent, hunts) in &mut walkers {
        if let Some(place) = sent.and_then(|sent| sent.0) {
            walker.walk_to(place);
        } else if let Some(hunts) = hunts {
            walker.within(hunts.1).run_to(hunts.0);
        }
    }
    for (door, asks) in std::mem::take(&mut hands.0).iter() {
        let door = doors.get_mut(*door).expect("a door");
        match *asks {
            Asks::Open(from) => door.open(from),
            Asks::Shut => door.shut(),
            Asks::Burst(from) => door.burst(from),
            Asks::Lock => door.lock(),
            Asks::Unlock => door.unlock(),
        }
    }
}

fn push(
    mut people: Query<'_, (Entity, &mut Transform3d, &Collider3d, &Pushes)>,
    space: Space3d<'_>,
    tick: Tick,
) {
    for (me, at, body, pushes) in &mut people {
        let moved = space
            .move_shape(at.position, body, pushes.0 * tick.dt())
            .except(me)
            .on(GROUND);
        at.follow(&moved);
    }
}

fn hear(used: Events<'_, DoorUsed3d>, mut heard: ResMut<'_, Heard>) {
    for used in used.read() {
        heard.0.push((used.how, used.by));
    }
}

fn house(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((push, orders, doors3d::step, walkers3d::step, hear));
    scene.rules(physics3d::step);
}

fn new_game(walls: &[(Vec3, Vec3)]) -> Game {
    let mut built = Walls::default();
    for &wall in walls {
        built.0.push(wall);
    }
    Game::new("Doors")
        .add(RulesModule::declared(
            module_path!(),
            "crate::doors3d",
            Some("rules of the doors"),
            None,
            (None, None, "it", None),
        ))
        .resource(built)
        .resource(Hands::default())
        .resource(Heard::default())
        .scene(house)
}

fn started(walls: &[(Vec3, Vec3)]) -> TestGame {
    let game = new_game(walls).test_setup().history_ticks(HISTORY).start();
    game.expect("the game starts")
}

const HISTORY: std::num::NonZeroUsize = std::num::NonZeroUsize::new(100).unwrap();

/// A wall 16 metres long across the way from the south to the north, with openings as wide as a leaf
/// at these places. It cannot be gone round.
fn wall(gaps: &[f32]) -> Vec<(Vec3, Vec3)> {
    let mut walls = vec![
        (vec3(-8, 1.5, 0), vec3(0.2, 3, 16)),
        (vec3(8, 1.5, 0), vec3(0.2, 3, 16)),
        (vec3(0, 1.5, -8), vec3(16, 3, 0.2)),
        (vec3(0, 1.5, 8), vec3(16, 3, 0.2)),
    ];
    let mut from = -8.0;
    for gap in gaps.iter().copied().chain([8.45]) {
        let to = gap - 0.45;
        walls.push((
            vec3(f32::midpoint(from, to), 1.5, 0),
            vec3(to - from, 3, 0.2),
        ));
        from = gap + 0.45;
    }
    for &gap in gaps {
        walls.push((vec3(gap, 2.55, 0), vec3(0.9, 0.9, 0.2)));
    }
    walls
}

fn leaf() -> Collider3d {
    let [wide, high, deep] = LEAF;
    Collider3d::cuboid(wide, high, deep).standing().on(GROUND)
}

fn hang(game: &mut TestGame, x: f32, door: &Door3d) -> Entity {
    game.spawn((Transform3d::at(x, 0, 0), leaf(), *door))
        .expect("a door")
}

fn body() -> Collider3d {
    Collider3d::capsule(0.3, 1.8).standing().on(PEOPLE)
}

fn send(game: &mut TestGame, from: Vec3, to: Vec3, walker: &Walker3d) -> Entity {
    game.spawn((Transform3d::from(from), body(), *walker, Sent(Some(to))))
        .expect("a walker")
}

fn at(game: &TestGame, entity: Entity) -> Vec3 {
    game.get::<Transform3d>(entity).expect("a place").position
}

fn walker(game: &TestGame, entity: Entity) -> Walker3d {
    game.get(entity).expect("a walker")
}

fn door(game: &TestGame, entity: Entity) -> Door3d {
    game.get(entity).expect("a door")
}

fn ask(game: &mut TestGame, door: Entity, asks: Asks) {
    let mut hands: Hands = game.resource().expect("the hands");
    hands.0.push((door, asks));
    game.set_resource(hands).expect("the hands");
}

fn heard(game: &TestGame) -> Vec<DoorUse> {
    let heard: Heard = game.resource().expect("what was heard");
    heard.0.iter().map(|(how, _)| *how).collect()
}

/// Step until a walker stands where he was sent, and give the ticks that took.
fn arrives(game: &mut TestGame, who: Entity, within: u32) -> u32 {
    for ticks in 1..=within {
        game.step().expect("a tick");
        if walker(game, who).arrived() {
            return ticks;
        }
    }
    let (going, at) = (walker(game, who).going(), at(game, who));
    panic!(
        "{going:?} at {at:?} after {within} ticks, having heard {:?}",
        heard(game)
    );
}

/// Whether somebody's middle is nearer to a leaf than half his width.
fn is_in(game: &TestGame, leaf: Entity, who: Entity) -> bool {
    let place: Transform3d = game.get(leaf).expect("a leaf");
    let to = at(game, who) - place.position;
    let on = |axis: Vec3| to.dot(place.rotation.rotate(axis));
    let gap = |axis: Vec3, half: f32| (on(axis).abs() - num(half)).max(0);
    let off = vec3(gap(Vec3::X, LEAF[0] / 2.0), 0, gap(Vec3::Z, LEAF[2] / 2.0));
    off.length() < 0.27
}

const SOUTH: Vec3 = Vec3::lit(0.0, 0.0, 4.0);
const NORTH: Vec3 = Vec3::lit(0.0, 0.0, -4.0);

/// He stops, opens it after his pause, goes through without touching it, and shuts it.
#[test]
fn a_walker_opens_a_door_and_shuts_it_behind_him() -> Result {
    let mut game = started(&wall(&[0.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings());
    let guard = send(&mut game, SOUTH, NORTH, &Walker3d::new().shuts_doors());
    let mut stood = 0;
    let mut ticks = 0;
    while ticks == 0 || !walker(&game, guard).arrived() {
        game.step()?;
        ticks += 1;
        assert!(
            ticks < 600,
            "{:?} at {:?}",
            walker(&game, guard).going(),
            at(&game, guard)
        );
        stood += u32::from(walker(&game, guard).going() == Going::AtDoor(front));
        assert!(
            !is_in(&game, front, guard),
            "tick {ticks} at {:?}",
            at(&game, guard)
        );
    }
    // Eight metres at 1.4 m/s take 343 ticks, setting off and stopping one second, and the door another.
    assert!((343..490).contains(&ticks), "{ticks}");
    assert!((24..70).contains(&stood), "{stood}");
    game.step_ticks(60)?;
    assert!(door(&game, front).is_shut());
    assert_eq!(
        heard(&game),
        [DoorUse::Reached, DoorUse::Opened, DoorUse::Shut]
    );
    let by: Heard = game.resource()?;
    assert!(by.0.iter().all(|(_, by)| *by == Some(guard)));
    Ok(())
}

/// He tries a locked door once and takes another. When there is none he stands before it, and goes on
/// when it is unlocked.
#[test]
fn a_locked_door_is_tried_and_gone_round() -> Result {
    let mut game = started(&wall(&[0.0, 4.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings().locked());
    let side = hang(&mut game, 4.0, &Door3d::swings());
    let guard = send(&mut game, SOUTH, NORTH, &Walker3d::new());
    arrives(&mut game, guard, 900);
    assert!(door(&game, front).is_shut() && door(&game, side).is_open());
    let locked = heard(&game)
        .iter()
        .filter(|how| **how == DoorUse::Locked)
        .count();
    assert_eq!(locked, 1);

    let mut game = started(&wall(&[0.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings().locked());
    let guard = send(&mut game, SOUTH, NORTH, &Walker3d::new());
    game.step_ticks(500)?;
    assert_eq!(walker(&game, guard).going(), Going::NoWay);
    assert!(at(&game, guard).z > 0.3, "{:?}", at(&game, guard));
    ask(&mut game, front, Asks::Unlock);
    arrives(&mut game, guard, 500);
    Ok(())
}

/// One forces it, one has the key, a ghost goes through and a dog stays out.
#[test]
fn each_walker_has_his_own_way_with_doors() {
    let run = |walker: &Walker3d| {
        let mut game = started(&wall(&[0.0]));
        let front = hang(&mut game, 0.0, &Door3d::swings().locked());
        let who = send(&mut game, SOUTH, NORTH, walker);
        game.step_ticks(600).expect("ten seconds");
        let north = at(&game, who).z < -3;
        (north, door(&game, front), heard(&game))
    };
    let (north, front, said) = run(&Walker3d::new().forces_doors(seconds(1.5)));
    assert!(north && front.is_open() && !front.is_locked(), "{said:?}");
    let struck = said.iter().filter(|how| **how == DoorUse::Struck).count();
    assert_eq!(
        (struck, said.last()),
        (3, Some(&DoorUse::Burst)),
        "{said:?}"
    );

    let (north, front, said) = run(&Walker3d::new().unlocks_doors());
    assert!(north && front.is_open() && !front.is_locked(), "{said:?}");

    let (north, front, said) = run(&Walker3d::new().passes_doors());
    assert!(
        north && front.is_shut() && front.is_locked() && said.is_empty(),
        "{said:?}"
    );

    let (north, front, said) = run(&Walker3d::new().leaves_doors());
    assert!(!north && front.is_shut() && said.is_empty(), "{said:?}");
}

/// Ten who come from both sides to one door are all through it in half a minute.
#[test]
fn a_crowd_comes_through_one_door() -> Result {
    let mut game = started(&wall(&[0.0]));
    hang(&mut game, 0.0, &Door3d::swings());
    let mut who = Vec::new();
    for index in 0..10_i32 {
        let side = if index % 2 == 0 { 1 } else { -1 };
        let x = num(0.9) * (index / 2) - num(1.8);
        let [from, to] = [side, -side].map(|side| vec3(x, 0, side * 4));
        who.push(send(&mut game, from, to, &Walker3d::new()));
    }
    for _ in 0..1800 {
        game.step()?;
        if who.iter().all(|&who| walker(&game, who).arrived()) {
            return Ok(());
        }
    }
    let left: Vec<_> = who
        .iter()
        .map(|&who| (walker(&game, who).going(), at(&game, who)))
        .collect();
    panic!("{left:?}");
}

/// A person in the way of a leaf is neither moved nor held by it, whether it opens or shuts.
#[test]
fn a_leaf_neither_throws_nor_pins_anybody() -> Result {
    let mut game = started(&wall(&[0.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings());
    let person = (Transform3d::at(0.1, 0, -0.5), body(), Walker3d::new());
    let person = game.spawn(person)?;
    let stood = at(&game, person);
    game.step_ticks(5)?;
    ask(&mut game, front, Asks::Open(SOUTH));
    game.step_ticks(30)?;
    assert!(!door(&game, front).is_open(), "it waits for him first");
    game.step_ticks(90)?;
    assert!(door(&game, front).is_open());
    // In the doorway of one that shuts he stays as long as he likes.
    game.set(person, Transform3d::at(0.1, 0, 0))?;
    game.step()?;
    ask(&mut game, front, Asks::Shut);
    game.step_ticks(240)?;
    assert!(!door(&game, front).is_shut());
    let now = at(&game, person);
    assert!(now.distance(vec3(0.1, 0, 0)) < 0.05, "{now:?}");
    game.set(person, Transform3d::from(stood + vec3(0, 0, -1)))?;
    game.step_ticks(60)?;
    assert!(door(&game, front).is_shut());

    // Somebody who presses against a leaf that opens on him is let through it, not flung.
    let pusher = game.spawn((Transform3d::at(0, 0, 2), body(), Pushes(vec3(0, 0, -2))))?;
    game.step_ticks(90)?;
    let before = at(&game, pusher);
    assert!(
        before.z > 0.3 && before.z < 0.4,
        "a shut one stops him: {before:?}"
    );
    ask(&mut game, front, Asks::Open(NORTH));
    let mut last = before;
    for _ in 0..180 {
        game.step()?;
        let now = at(&game, pusher);
        assert!(now.distance(last) < 0.04, "{last:?} {now:?}");
        last = now;
    }
    assert!(last.z < -2, "{last:?}");
    Ok(())
}

/// A crate behind it keeps it shut, which is said, and whoever wanted through goes elsewhere.
#[test]
fn a_crate_behind_a_door_keeps_it_shut() -> Result {
    let mut game = started(&wall(&[0.0, 4.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings().one_way());
    hang(&mut game, 4.0, &Door3d::swings());
    let crated = Collider3d::cuboid(0.8, 0.8, 0.8).standing().on(GROUND);
    game.spawn((Transform3d::at(0.2, 0, -0.5), crated))?;
    let guard = send(&mut game, SOUTH, NORTH, &Walker3d::new());
    arrives(&mut game, guard, 1200);
    assert!(!door(&game, front).is_open());
    assert!(
        heard(&game).contains(&DoorUse::Blocked),
        "{:?}",
        heard(&game)
    );
    Ok(())
}

/// Two leaves are one door. Others slide and lift, and each goes only where the level lets it.
#[test]
fn leaves_pair_slide_lift_and_stop_at_walls() -> Result {
    let mut game = started(&[]);
    let left = hang(&mut game, 0.0, &Door3d::swings().locked());
    let right = hang(&mut game, 0.9, &Door3d::swings().on_the_right());
    let slides = hang(&mut game, 5.0, &Door3d::slides().shuts_after(seconds(1)));
    let lifts = hang(&mut game, -5.0, &Door3d::lifts().takes(seconds(2)));
    game.step()?;
    assert!(door(&game, right).is_locked(), "they lock together");
    ask(&mut game, right, Asks::Open(SOUTH));
    game.step_ticks(60)?;
    assert!(door(&game, left).is_shut() && door(&game, right).is_shut());
    ask(&mut game, right, Asks::Unlock);
    ask(&mut game, right, Asks::Open(SOUTH));
    ask(&mut game, slides, Asks::Open(SOUTH));
    ask(&mut game, lifts, Asks::Open(SOUTH));
    game.step_ticks(60)?;
    // Away from the south is to the north, and each leaf's middle is beside its own hinge.
    let [a, b] = [left, right].map(|leaf| at(&game, leaf));
    assert!(
        a.z < -0.4 && b.z < -0.4 && a.x < -0.4 && b.x > 1.3,
        "{a:?} {b:?}"
    );
    assert!(at(&game, slides).distance(vec3(4.1, 0, 0)) < 0.01);
    assert!(!door(&game, lifts).is_open());
    game.step_ticks(120)?;
    assert!(at(&game, lifts).distance(vec3(-5, 2.1, 0)) < 0.01);
    assert!(door(&game, slides).is_shut(), "it shuts by itself");
    ask(&mut game, right, Asks::Shut);
    ask(&mut game, left, Asks::Lock);
    game.step_ticks(60)?;
    assert!(
        [left, right]
            .iter()
            .all(|&leaf| door(&game, leaf).is_shut())
    );
    ask(&mut game, left, Asks::Burst(NORTH));
    game.step_ticks(20)?;
    assert!(at(&game, right).z > 0.4 && !door(&game, right).is_locked());

    // A wall square to it lets it open to there and no farther.
    let beside = (vec3(-0.75, 1.5, -1.5), vec3(0.2, 3, 2));
    let mut game = started(&[beside]);
    let front = hang(&mut game, 0.0, &Door3d::swings().turns(Angle::degrees(170)));
    ask(&mut game, front, Asks::Open(SOUTH));
    game.step_ticks(90)?;
    let place: Transform3d = game.get(front)?;
    assert!(
        place.position.x > -0.62 && place.position.z < -0.3,
        "{place:?}"
    );
    Ok(())
}

/// A chase through a door is the same after a rewind, from a save and in a replay.
#[test]
fn a_door_is_part_of_the_world() -> Result {
    let walls = wall(&[0.0]);
    let mut game = started(&walls);
    hang(&mut game, 0.0, &Door3d::swings().shuts_after(seconds(0.5)));
    send(&mut game, SOUTH, NORTH, &Walker3d::new());
    game.step_ticks(130)?;
    game.start_recording()?;
    let mut seen = Vec::new();
    for _ in 0..95 {
        game.step()?;
        seen.push(game.digest());
    }
    let run = game.finish_recording().expect("a recording");
    assert_eq!(new_game(&walls).play_run(run)?.digest(), seen[94]);
    game.rewind(95)?;
    for digest in seen {
        game.step()?;
        assert_eq!(game.digest(), digest);
    }
    Ok(())
}

/// A guard sees nobody through a shut door and hears him half as far.
#[test]
fn a_shut_door_hides_and_muffles() -> Result {
    let mut game = started(&wall(&[0.0]));
    let front = hang(&mut game, 0.0, &Door3d::swings());
    let senses = Senses3d::of(PEOPLE).sight(12, Angle::degrees(120));
    let facing = Transform3d::from(NORTH).facing(vec3(0, 0, 1));
    let guard = game.spawn((facing, body(), Walker3d::new(), senses))?;
    let thief = game.spawn((Transform3d::from(SOUTH), body()))?;
    let bang = |game: &mut TestGame| -> Result<bool> {
        game.run(|mut noises: ResMut<'_, Noises3d>| noises.make(SOUTH, 12))?;
        game.step_ticks(2)?;
        let hears = game.get::<Senses3d>(guard)?.heard().is_some();
        game.step_ticks(1200)?;
        Ok(hears)
    };
    game.step_ticks(60)?;
    assert!(game.get::<Senses3d>(guard)?.sees().is_none());
    assert!(!bang(&mut game)?, "eight metres of twelve, halved");
    ask(&mut game, front, Asks::Open(SOUTH));
    game.step_ticks(120)?;
    let seen = game.get::<Senses3d>(guard)?.sees();
    assert_eq!(seen.and_then(|seen| seen.who), Some(thief));
    game.despawn(thief)?;
    game.step_ticks(1200)?;
    assert!(bang(&mut game)?);
    Ok(())
}

/// Sent within reach of somebody he comes that near, or until they touch.
#[test]
fn a_hunter_comes_as_near_as_he_is_told() -> Result {
    for (within, near) in [(1.0, 0.85..1.4), (0.8, 0.65..1.2), (0.0, 0.6..0.78)] {
        let mut game = started(&[]);
        let hare = game.spawn((Transform3d::at(3, 0, 0), body()))?;
        let hunts = Hunts(hare, num(within));
        let fox = game.spawn((Transform3d::at(-3, 0, 0), body(), Walker3d::new(), hunts))?;
        arrives(&mut game, fox, 400);
        game.step_ticks(30)?;
        let apart = at(&game, fox).distance(at(&game, hare));
        let near = num(near.start)..num(near.end);
        assert!(near.contains(&apart), "within {within}: {apart:?}");
    }
    Ok(())
}

#[test]
fn a_door_without_its_step_or_its_collider_is_refused() -> Result {
    let mut game = Game::new("Unstepped")
        .component::<Door3d>()
        .component::<Collider3d>()
        .scene(|_: &mut Scene| {})
        .test()?;
    let hung = game.spawn((Transform3d::ORIGIN, leaf(), Door3d::swings()));
    assert_eq!(hung.expect_err("no step").code(), "T0633");
    let mut game = started(&[]);
    game.spawn((Transform3d::ORIGIN, Door3d::swings()))?;
    assert_eq!(game.step().expect_err("no collider").code(), "T0634");
    Ok(())
}
