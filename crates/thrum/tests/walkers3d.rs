//! Walkers in a 3D game through the SDK's public names, with no window.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

const GROUND: Layer = Layer::new("ground");
const GLASS: Layer = Layer::new("glass");

/// What the rules of a test tell every walker.
#[derive(Component, Default)]
struct Sent(Option<Vec3>);

fn orders(mut walkers: Query<'_, (&mut Walker3d, &Sent)>) {
    for (walker, sent) in &mut walkers {
        if let Some(place) = sent.0 {
            walker.walk_to(place);
        }
    }
}

/// Two more parts for somebody who already has six.
#[derive(Component)]
struct Badge(u32);
#[derive(Component)]
struct Hat;

fn badges(guards: Query<'_, &Badge, With<Hat>>) {
    assert!(guards.iter().all(|badge| badge.0 == 7));
}

/// The walls of a test's yard, by their middle and size, and one that it raises and drops.
#[derive(Resource, Default)]
struct Walls {
    built: List<(Vec3, Vec3), 8>,
    wanted: Option<(Vec3, Vec3)>,
    piece: Option<LevelPiece>,
}

fn build(mut level: LevelMut3d<'_>, walls: Res<'_, Walls>) {
    for &(at, size) in walls.built.iter() {
        level.add_box(at, size, GROUND);
    }
}

fn raise(mut level: LevelMut3d<'_>, mut walls: ResMut<'_, Walls>) {
    match (walls.wanted, walls.piece) {
        (Some((at, size)), None) => walls.piece = Some(level.add_box(at, size, GROUND)),
        (None, Some(piece)) => {
            level.remove(piece);
            walls.piece = None;
        }
        _ => {}
    }
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((raise, orders, badges, walkers3d::step, physics3d::step));
}

fn started(walls: &[(Vec3, Vec3)]) -> TestGame {
    new_game(walls)
        .test_setup()
        .history_ticks(HISTORY)
        .start()
        .expect("the game starts")
}

/// Ticks a test can rewind.
const HISTORY: std::num::NonZeroUsize = std::num::NonZeroUsize::new(100).unwrap();

fn new_game(walls: &[(Vec3, Vec3)]) -> Game {
    let mut yard_walls = Walls::default();
    for &wall in walls {
        yard_walls.built.push(wall);
    }
    Game::new("Walkers")
        .add(RulesModule::declared(
            module_path!(),
            "crate::walkers3d",
            Some("walker rules"),
            None,
            (None, None, "it", None),
        ))
        .component::<Sent>()
        .resource(yard_walls)
        .scene(yard)
}

fn body() -> Collider3d {
    Collider3d::capsule(0.35, 1.8).standing()
}

fn send(game: &mut TestGame, from: Vec3, to: Vec3) -> Entity {
    game.spawn((
        Transform3d::from(from),
        body(),
        Walker3d::new(),
        Sent(Some(to)),
    ))
    .expect("a walker")
}

fn at(game: &TestGame, entity: Entity) -> Vec3 {
    game.get::<Transform3d>(entity).expect("a place").position
}

fn walker(game: &TestGame, entity: Entity) -> Walker3d {
    game.get(entity).expect("a walker")
}

/// Step until a walker stands where it was sent, and give the ticks that took.
fn arrives(game: &mut TestGame, who: Entity, within: u32) -> u32 {
    for ticks in 1..=within {
        game.step().expect("a tick");
        if walker(game, who).arrived() {
            return ticks;
        }
    }
    let (walker, at) = (walker(game, who), at(game, who));
    panic!("{:?} at {at:?} after {within} ticks", walker.going());
}

const WALL: (Vec3, Vec3) = (Vec3::lit(0.0, 1.5, 0.0), Vec3::lit(1.0, 3.0, 8.0));

fn set_wall(game: &mut TestGame, wall: Option<(Vec3, Vec3)>) {
    let mut walls: Walls = game.resource().expect("the walls");
    walls.wanted = wall;
    game.set_resource(walls).expect("the walls");
}

#[test]
fn a_walker_goes_round_a_wall_and_stands() -> Result {
    let mut game = started(&[WALL]);
    let guard = send(&mut game, vec3(-3, 0, 0), vec3(3, 0, 0));
    let mut furthest = Num::ZERO;
    let mut ticks = 0;
    while ticks == 0 || !walker(&game, guard).arrived() {
        game.step()?;
        ticks += 1;
        let place = at(&game, guard);
        furthest = furthest.max(place.z.abs());
        let off = vec3((place.x.abs() - 0.5).max(0), 0, (place.z.abs() - 4).max(0));
        assert!(
            off.length() > 0.34,
            "in the wall at {place:?}, tick {ticks}"
        );
        assert!(ticks < 900, "{:?} at {place:?}", walker(&game, guard));
    }
    let place = at(&game, guard);
    assert!(place.distance(vec3(3, 0, 0)) < 0.15, "{place:?}");
    assert!(furthest > 4.2 && furthest < 5.5, "{furthest:?}");
    // Round the wall it is 10.8 m, at 1.4 m a second.
    assert!((450..620).contains(&ticks), "{ticks}");
    game.step_ticks(120)?;
    assert!(walker(&game, guard).stood() > seconds(1.9));
    assert_eq!(walker(&game, guard).velocity(), Vec3::ZERO);
    Ok(())
}

/// A wall raised across the way sends him round it, and one dropped lets him through again.
/// A lantern that hangs over his head is not in his way, however near he passes.
#[test]
fn he_walks_on_under_what_hangs_above_him() -> Result {
    let mut ticks = Vec::new();
    for lantern in [false, true] {
        let mut game = started(&[]);
        if lantern {
            game.spawn((Transform3d::at(0.2, 2.5, 0.2), Collider3d::sphere(0.55)))?;
        }
        let guard = send(&mut game, vec3(-3, 0, 0), vec3(0.8, 0, 0));
        ticks.push(arrives(&mut game, guard, 400));
    }
    assert_eq!(ticks[0], ticks[1]);
    Ok(())
}

#[test]
fn a_wall_raised_and_dropped_changes_the_way() {
    let mut game = started(&[]);
    let (west, east) = (vec3(-3, 0, 0), vec3(3, 0, 0));
    let straight = send(&mut game, west, east);
    let free = arrives(&mut game, straight, 400);
    set_wall(&mut game, Some(WALL));
    game.set(straight, Sent(Some(west))).expect("an order");
    let round = arrives(&mut game, straight, 900);
    set_wall(&mut game, None);
    game.set(straight, Sent(Some(east))).expect("an order");
    let again = arrives(&mut game, straight, 400);
    assert!(round > free + 200, "{free} and {round}");
    assert!(again.abs_diff(free) < 10, "{free} and {again}");
}

/// On either side of the line between two tiles another box was the one to go round, and he stood there
/// for ever, all alone.
#[test]
fn he_does_not_stop_on_the_line_between_two_tiles() {
    let boxes = [
        ([7.224_113_5, -11.676_901], 3.525_465),
        ([3.742_385_9, -14.667_938], 0.902_706_9),
        ([2.814_024, -9.512_537], 1.161_893_6),
        ([0.947_225_6, -13.007_77], 0.471_278_16),
        ([2.719_299_3, -9.999_919], 0.369_785_85),
    ];
    let boxes = boxes.map(|([x, z], width)| (vec3(x, 1, z), vec3(width, 2, 0.6)));
    let goal = vec3(9.186_445, 0, -17.982_395);
    for from in [(5.6, -10.5), (5.927_158_4, -6.411_791), (5.0, -9.5)] {
        let mut game = started(&boxes);
        let who = send(&mut game, vec3(from.0, 0, from.1), goal);
        arrives(&mut game, who, 900);
        assert!(at(&game, who).distance(goal) < 0.15);
    }
}

/// Sent far over open ground that is not made yet, he waits for it and is never told there is no way.
#[test]
fn he_waits_for_ground_that_is_still_to_be_made() -> Result {
    let mut game = started(&[]);
    game.step()?;
    let who = send(&mut game, vec3(0, 0, 0), vec3(-90, 0, 150));
    let mut waited = 0;
    while waited < 200 {
        game.step()?;
        match walker(&game, who).going() {
            Going::Waiting => waited += 1,
            Going::Walking => break,
            other => panic!("{other:?} after {waited} ticks"),
        }
    }
    assert!((5..60).contains(&waited), "{waited}");
    for _ in 0..120 {
        game.step()?;
    }
    let gone = at(&game, who);
    let way = vec3(-90, 0, 150).normalized_or_zero();
    assert!((way * gone.dot(way) - gone).length() < 1, "{gone:?}");
    Ok(())
}

/// Behind a shut ring no way leads to him, and he sets off as soon as one does.
/// Another place is another order, and the ground there is still to be made, whether he stands or walks
/// when he is told. He never says that no way leads there.
#[test]
fn a_second_order_waits_for_its_ground_too() -> Result {
    let mut game = started(&[]);
    let who = send(&mut game, Vec3::ZERO, vec3(1, 0, 0));
    arrives(&mut game, who, 200);
    // Longer than it takes till he looks for ground of himself.
    for (to, ticks) in [
        (vec3(40, 0, 0), 90),
        (vec3(0, 0, -45), 90),
        (vec3(-60, 0, 30), 30),
    ] {
        game.set(who, Sent(Some(to)))?;
        for _ in 0..ticks {
            game.step()?;
            let going = walker(&game, who).going();
            assert!(
                matches!(going, Going::Waiting | Going::Walking),
                "{going:?}"
            );
        }
        assert_eq!(walker(&game, who).going(), Going::Walking);
    }
    Ok(())
}

/// Whoever is carried off, by a rule or by a player who shoulders him along, goes back to his post.
#[test]
fn one_who_is_taken_off_his_place_goes_back() -> Result {
    let post = vec3(2, 0, 0);
    let mut game = started(&[]);
    let who = send(&mut game, Vec3::ZERO, post);
    arrives(&mut game, who, 200);
    game.step_ticks(60)?;
    game.set(who, Transform3d::at(2.7, 0, 0))?;
    game.step_ticks(60)?;
    assert!(
        walker(&game, who).stood() > seconds(1),
        "a nudge is nothing"
    );
    // As far off as this the ground is still to be made.
    for off in [vec3(-2, 0, 0), vec3(30, 0, 30)] {
        game.set(who, Transform3d::from(off))?;
        game.step()?;
        assert!(!walker(&game, who).arrived() && walker(&game, who).stood() == Seconds::ZERO);
        arrives(&mut game, who, 2_400);
        assert!(at(&game, who).distance(post) < 0.15);
    }
    // One who was told to stand where he is has no place to go back to.
    game.set(who, Sent(None))?;
    let mut stands = walker(&game, who);
    stands.stop();
    game.set(who, stands)?;
    game.set(who, Transform3d::at(-3, 0, 0))?;
    game.step_ticks(60)?;
    assert!(walker(&game, who).arrived() && at(&game, who).x < -2.9);
    Ok(())
}

/// Forty sent to one spot stand round it, and none of those in the press sets off again and again.
#[test]
fn a_crowd_round_one_spot_comes_to_rest() -> Result {
    let mut game = started(&[]);
    let all: Vec<Entity> = (0..40)
        .map(|i| {
            let out = Angle::turns(Num::from(i) / 40).direction_xz();
            send(&mut game, out * (6 + i % 3), Vec3::ZERO)
        })
        .collect();
    game.step_ticks(720)?;
    let before: Vec<Vec3> = all.iter().map(|&who| at(&game, who)).collect();
    game.step_ticks(120)?;
    for (&who, before) in all.iter().zip(before) {
        assert!(walker(&game, who).stood() > seconds(2), "{who:?}");
        assert!(at(&game, who).distance(before) < 0.05, "{who:?}");
    }
    Ok(())
}

/// Where no ground is near, he says so and does not walk on the spot for ever.
#[test]
fn he_finds_no_way_where_there_is_no_ground() -> Result {
    let post = (vec3(0, 8, 0), vec3(0.4, 16, 0.4));
    let mut game = started(&[post]);
    let on_a_post = send(&mut game, vec3(0, 16, 0), vec3(10, 0, 0));
    let sent_too_far = send(&mut game, vec3(5, 0, 5), vec3(1.0e9, 0, 0));
    let too_far_out = send(&mut game, vec3(8_000, 0, 0), vec3(8_010, 0, 0));
    game.step_ticks(120)?;
    for who in [on_a_post, sent_too_far, too_far_out] {
        assert_eq!(walker(&game, who).going(), Going::NoWay);
        assert_eq!(walker(&game, who).velocity(), Vec3::ZERO);
    }
    Ok(())
}

#[test]
fn a_walker_shut_out_goes_as_near_as_he_can_and_on_when_it_opens() -> Result {
    let ring = [
        (vec3(4, 1, -2), vec3(4.4, 2, 0.4)),
        (vec3(4, 1, 2), vec3(4.4, 2, 0.4)),
        (vec3(6, 1, 0), vec3(0.4, 2, 4)),
    ];
    let gate = (vec3(2, 1, 0), vec3(0.4, 2, 4));
    let mut game = started(&ring);
    set_wall(&mut game, Some(gate));
    let who = send(&mut game, vec3(-3, 0, 0), vec3(3, 0, 0));
    for _ in 0..360 {
        game.step()?;
    }
    let shut_out = walker(&game, who);
    assert_eq!(shut_out.going(), Going::NoWay);
    assert!(
        shut_out.stood() > seconds(1),
        "{shut_out:?} at {:?}",
        at(&game, who)
    );
    let near = at(&game, who);
    assert!(near.distance(vec3(1.45, 0, 0)) < 0.2, "{near:?}");
    set_wall(&mut game, None);
    let ticks = arrives(&mut game, who, 200);
    assert!(ticks > 50 && at(&game, who).distance(vec3(3, 0, 0)) < 0.15);
    Ok(())
}

/// Many walls at once cost more than a tick may spend. While their tiles wait the ground is as it was,
/// and a rewind, an image and a replay go on just as the game did.
#[test]
fn what_waits_is_part_of_the_world() -> Result {
    // Posts far out, so that all the ground between them is made on entering.
    let posts = [(28, 28), (28, -28), (-28, 28), (-28, -28)];
    let posts = posts.map(|(x, z)| (vec3(x, 1, z), vec3(1, 2, 1)));
    let mut game = started(&posts);
    let who = send(&mut game, vec3(-3, 0, 0.3), vec3(3, 0, 0));
    game.step_ticks(5)?;
    set_wall(&mut game, Some((vec3(14, 1.5, 0), vec3(26, 3, 50))));
    game.step()?;
    let waits = |game: &TestGame| {
        let ground: walkers3d::WalkersGround3d = game.resource().expect("the ground");
        format!("{ground:?}").matches("Changed {").count()
    };
    assert!(waits(&game) > 0, "nothing waits");
    game.start_recording()?;
    let mut seen = Vec::new();
    for _ in 0..90 {
        game.step()?;
        seen.push(game.digest());
    }
    assert_eq!(waits(&game), 0);
    let run = game.finish_recording().expect("a recording");
    assert!(run.starts_from_image());
    assert_eq!(new_game(&posts).play_run(run)?.digest(), seen[89]);
    game.rewind(90)?;
    assert!(waits(&game) > 0);
    for digest in seen {
        game.step()?;
        assert_eq!(game.digest(), digest);
    }
    assert!(at(&game, who).x < 1);
    Ok(())
}

/// Code built anew takes the made tiles over beside the world, and the game goes on as it would have.
#[test]
fn a_code_reload_hands_the_made_ground_over() -> Result {
    let mut game = started(&[WALL]);
    send(&mut game, vec3(-3, 0, 0.3), vec3(3, 0, 0));
    game.step_ticks(20)?;
    let handoff = game.__take_reload_handoff()?;
    assert!(handoff.contains(r#""made":[["#), "no tile is handed over");
    Walkers3d::__forget_ground();
    let (mut after, kept, refusal, ..) = new_game(&[WALL]).__start_for_reload(&handoff)?;
    assert!(kept, "{refusal:?}");
    for _ in 0..60 {
        game.step()?;
        after.step()?;
        assert_eq!(after.digest(), game.digest());
    }
    Ok(())
}

fn glaze(mut level: LevelMut3d<'_>) {
    level.add_box(WALL.0, WALL.1, GLASS);
}

/// What `on` leaves out is no wall to him.
#[test]
fn he_walks_through_what_his_layers_leave_out() -> Result {
    let mut game = started(&[]);
    game.run(glaze)?;
    let round = send(&mut game, vec3(-3, 0, 0), vec3(3, 0, 0));
    let mut through = walker(&game, round).on(GROUND);
    through.walk_to(vec3(3, 0, 0.5));
    let through = game.spawn((Transform3d::at(-3, 0, 0.5), body(), through))?;
    let straight = arrives(&mut game, through, 400);
    assert!(arrives(&mut game, round, 900) > 200, "{straight}");
    Ok(())
}

/// Thrown, he lands and goes on with his order.
#[test]
fn a_push_throws_him_and_he_goes_on() -> Result {
    let mut game = started(&[]);
    let who = send(&mut game, vec3(-3, 0, 0), vec3(3, 0, 0));
    game.step_ticks(60)?;
    let mut pushed = walker(&game, who);
    pushed.push(vec3(0, 4, 3));
    game.set(who, pushed)?;
    let mut highest = Num::ZERO;
    game.step()?;
    assert_eq!(walker(&game, who).going(), Going::Falling);
    while walker(&game, who).going() == Going::Falling {
        game.step()?;
        highest = highest.max(at(&game, who).y);
    }
    assert!(highest > 0.6 && highest < 1, "{highest:?}");
    assert!(at(&game, who).z > 1, "{:?}", at(&game, who));
    arrives(&mut game, who, 400);
    assert!(at(&game, who).y.abs() < 0.02);
    Ok(())
}

/// Steps of exactly 0.3 m are walked up, and a platform of 1.5 m is reached by them alone.
#[test]
fn he_climbs_stairs_to_a_terrace() {
    let mut walls = vec![(vec3(6, 0.75, 0), vec3(6, 1.5, 6))];
    for step in 1..5 {
        let height = num(0.3) * step;
        let x = num(0.75) + num(0.5) * step;
        walls.push((vec3(x, height / 2, 0), vec3(0.5, height, 3)));
    }
    let mut game = started(&walls);
    let who = send(&mut game, vec3(-3, 0, 4), vec3(7, 1.5, 2));
    let mut last = at(&game, who);
    for _ in 0..900 {
        game.step().expect("a tick");
        let place = at(&game, who);
        assert!((place.y - last.y).abs() < 0.1, "from {last:?} to {place:?}");
        last = place;
    }
    let climber = walker(&game, who);
    assert!(climber.arrived(), "{climber:?} at {last:?}");
    assert!(last.distance(vec3(7, 1.5, 2)) < 0.15, "{last:?}");
}

const LEDGES: i32 = 60;

/// Pairs of floors, one just a step above the other, each pair at a height of its own.
fn ledges(mut level: LevelMut3d<'_>) {
    for of in 0..LEDGES {
        let (low, z) = (ledge(of), of * 3);
        level.add_box(vec3(-2, low - 0.1, z), vec3(4, 0.2, 2), GROUND);
        level.add_box(vec3(2, low + 0.3 - 0.1, z), vec3(4, 0.2, 2), GROUND);
    }
}

fn ledge(of: i32) -> Num {
    num(0.173) * (of + 3)
}

/// A step of just what a walk climbs is climbed whatever height it stands at.
#[test]
fn he_climbs_a_step_of_the_limit_at_any_height() {
    let mut game = Game::new("Walkers")
        .add(RulesModule::declared(
            module_path!(),
            "crate::walkers3d",
            Some("walker rules"),
            None,
            (None, None, "it", None),
        ))
        .component::<Sent>()
        .scene(|scene: &mut Scene| {
            scene.on_enter(ledges);
            scene.rules((orders, walkers3d::step, physics3d::step));
        })
        .test()
        .expect("the game starts");
    let sent: Vec<_> = (0..LEDGES)
        .map(|of| {
            let place = |x: f32, up: Num| vec3(num(x), ledge(of) + up, of * 3);
            let from = place(-0.8, num(0.0));
            let radius = [0.25, 0.3, 0.35, 0.4][usize::try_from(of % 4).unwrap()];
            let body = Collider3d::capsule(num(radius), 1.8).standing();
            let to = Sent(Some(place(0.8, num(0.3))));
            game.spawn((Transform3d::from(from), body, Walker3d::new(), to))
                .expect("a walker")
        })
        .collect();
    for _ in 0..240 {
        game.step().expect("a tick");
    }
    let below: Vec<_> = (0..LEDGES)
        .filter(|&of| {
            let who = sent[usize::try_from(of).unwrap()];
            !walker(&game, who).arrived()
        })
        .map(|of| {
            let who = sent[usize::try_from(of).unwrap()];
            (
                of % 4,
                ledge(of),
                at(&game, who) - vec3(0, ledge(of), of * 3),
                walker(&game, who).going(),
            )
        })
        .collect();
    assert!(below.is_empty(), "{} stay below: {below:?}", below.len());
}

/// A crate thrown at him bounces off, and once it lies still he walks round it.
#[test]
fn a_crate_bounces_off_him_and_then_is_a_wall() -> Result {
    let mut game = started(&[]);
    let who = game.spawn((
        Transform3d::ORIGIN,
        body(),
        Body3d::kinematic(),
        Walker3d::new(),
        Sent(None),
        Model::capsule(0.25, 1.8).standing(),
        Badge(7),
        Hat,
    ))?;
    let thrown = game.spawn((
        Transform3d::at(4, 1, 0),
        Collider3d::cuboid(0.8, 0.8, 0.8),
        Body3d::dynamic().density(200).moving(vec3(-12, 1, 0)),
    ))?;
    let mut nearest = Num::from(4);
    for _ in 0..240 {
        game.step()?;
        nearest = nearest.min(at(&game, thrown).x);
    }
    assert!(nearest > 0.6, "{nearest:?}");
    assert!(at(&game, who).length() < 0.5, "{:?}", at(&game, who));
    // It lies still for a second and is ground from then on.
    let lies = at(&game, thrown);
    game.set(who, Sent(Some(lies + vec3(2, -0.4, 0))))?;
    let mut clear = Num::from(4);
    for _ in 0..400 {
        game.step()?;
        clear = clear.min(at(&game, who).distance(lies));
    }
    assert!(walker(&game, who).arrived());
    assert!(clear > 0.7, "{clear:?}");
    assert!(at(&game, thrown).distance(lies) < 0.05);
    Ok(())
}

fn hunt(mut walkers: Query<'_, (Entity, &mut Walker3d)>, prey: Res<'_, Prey>) {
    for (me, walker) in &mut walkers {
        if let Some(prey) = prey.0
            && me != prey
        {
            walker.run_to(prey);
        }
    }
}

#[derive(Resource, Default)]
struct Prey(Option<Entity>);

fn chase(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.rules((hunt, walkers3d::step));
}

/// He stops a metre short of somebody, looks at him, and follows when he goes.
#[test]
fn a_walker_sent_to_somebody_stops_short_and_follows() -> Result {
    let mut game = Game::new("Chase")
        .resource(Prey::default())
        .scene(chase)
        .test()?;
    let hare = game.spawn((Transform3d::at(5, 0, 0), body(), Walker3d::new()))?;
    game.set_resource(Prey(Some(hare)))?;
    let dog = game.spawn((Transform3d::at(-5, 0, 0), body(), Walker3d::new()))?;
    let ticks = arrives(&mut game, dog, 400);
    // Nine metres at four metres a second.
    assert!((135..240).contains(&ticks), "{ticks}");
    let apart = at(&game, dog).distance(at(&game, hare));
    assert!(apart > 0.9 && apart < 1.4, "{apart:?}");
    game.set(hare, Transform3d::at(5, 0, 6))?;
    game.step()?;
    assert_eq!(walker(&game, dog).going(), Going::Walking);
    arrives(&mut game, dog, 400);
    game.step_ticks(60)?;
    let apart = at(&game, hare) - at(&game, dog);
    assert!(apart.length() < 1.4, "{apart:?}");
    let looks = game.get::<Transform3d>(dog)?.rotation.forward();
    assert!(looks.dot(apart.normalized_or_zero()) > 0.98, "{looks:?}");
    Ok(())
}

/// Under a bird that no way leads to he stands as near as he can, and goes along below it as it flies.
#[test]
fn a_walker_goes_along_under_what_he_cannot_reach() -> Result {
    let mut game = Game::new("Bird")
        .resource(Prey::default())
        .scene(chase)
        .test()?;
    let bird = game.spawn((Transform3d::at(4, 5, 0),))?;
    game.set_resource(Prey(Some(bird)))?;
    let cat = game.spawn((Transform3d::ORIGIN, body(), Walker3d::new()))?;
    for z in [0, 6] {
        game.set(bird, Transform3d::at(4, 5, z))?;
        game.step_ticks(240)?;
        assert_eq!(walker(&game, cat).going(), Going::NoWay);
        assert!(walker(&game, cat).stood() > seconds(1));
        assert!(at(&game, cat).distance(vec3(4, 0, z)) < 0.2);
    }
    Ok(())
}

#[test]
fn what_cannot_walk_is_refused() -> Result {
    let refused = |collider: Collider3d, walker: Walker3d, words: &str| {
        let mut game = started(&[]);
        game.spawn((Transform3d::ORIGIN, collider, walker))
            .expect("the spawn");
        let error = game.step().expect_err(words);
        assert_eq!(error.code(), "T0628", "{error}");
        assert!(error.to_string().contains(words), "{error}");
    };
    refused(Collider3d::cuboid(1, 1, 1), Walker3d::new(), "no capsule");
    refused(Collider3d::capsule(0.35, 1.8), Walker3d::new(), "stand");
    refused(body().sensor(), Walker3d::new(), "sensor");

    let mut game = started(&[]);
    for size in [0.2, 0.3, 0.4, 0.5, 0.6] {
        let body = Collider3d::capsule(size, 1.8).standing();
        game.spawn((Transform3d::at(num(size) * 20, 0, 0), body, Walker3d::new()))?;
    }
    assert_eq!(game.step().expect_err("five sorts").code(), "T0629");

    let mut game = Game::new("Unstepped")
        .component::<Walker3d>()
        .component::<Collider3d>()
        .scene(|_: &mut Scene| {})
        .test()?;
    let error = game
        .spawn((Transform3d::ORIGIN, body(), Walker3d::new()))
        .expect_err("a scene without the step");
    assert_eq!(error.code(), "T0627", "{error}");
    Ok(())
}

fn ask(walkable: Walkable3d<'_>, mut random: Random, mut found: ResMut<'_, Found>) {
    let glade = vec3(0, 0, 10);
    for _ in 0..32 {
        found.0.push(walkable.somewhere(glade, 5, &mut random));
    }
    found.1 = walkable.nearest(vec3(0, 0, 0));
    found.2 = walkable.way(vec3(-3, 0, 0), vec3(3, 0, 0));
    found.3 = walkable.way(vec3(-3, 0, 0), vec3(30, 9, 0));
}

#[derive(Resource, Default)]
struct Found(List<Vec3, 32>, Option<Vec3>, Option<Num>, Option<Num>);

fn glade(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter((build, ask));
    scene.rules(walkers3d::step);
}

/// A rule that enters a scene has the ground it asks about, as the walls it built leave it.
#[test]
fn a_rule_asks_where_one_can_walk() -> Result {
    let mut walls = Walls::default();
    walls.built.push(WALL);
    let mut game = Game::new("Glade")
        .resource(walls)
        .resource(Found::default())
        .scene(glade)
        .test()?;
    game.step()?;
    let found: Found = game.resource()?;
    let glade = vec3(0, 0, 10);
    assert!(found.0.iter().all(|place| place.distance(glade) < 5.01));
    let wide = |axis: fn(&Vec3) -> Num| {
        let [mut least, mut most] = [axis(&glade); 2];
        for place in found.0.iter().map(axis) {
            least = least.min(place);
            most = most.max(place);
        }
        most - least
    };
    assert!(wide(|place| place.x) > 5 && wide(|place| place.z) > 5);
    let beside = found.1.expect("ground beside the wall");
    assert!(beside.x.abs() > 0.8 && beside.x.abs() < 1, "{beside:?}");
    let way = found.2.expect("a way round the wall");
    assert!(way > 10.5 && way < 11.5, "{way:?}");
    assert_eq!(found.3, None);
    Ok(())
}
