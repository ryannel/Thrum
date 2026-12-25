//! Joints in a 3D game through the SDK's public names: the door, the chain, the crane and the
//! bridge of the book, with no window.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

use self::works::{Snapped, listen};

const STONE: Layer = Layer::new("stone");

fn yard() -> TestGame {
    Game::new("Joints in 3D")
        .resource(Snapped::default())
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(STONE));
            scene.rules((physics3d::step, listen));
        })
        .test()
        .expect("the game starts")
}

fn at(game: &TestGame, entity: Entity) -> Vec3 {
    game.get::<Transform3d>(entity)
        .expect("a transform")
        .position
}

fn asleep(game: &TestGame, entity: Entity) -> bool {
    game.get::<Body3d>(entity).expect("a body").asleep()
}

fn hinge(game: &TestGame, entity: Entity) -> Hinge3d {
    game.get(entity).expect("a hinge")
}

fn snapped(game: &TestGame) -> Vec<Broke3d> {
    let snapped = game.resource::<Snapped>().expect("what broke");
    snapped.0.iter().copied().collect()
}

fn door(hinge: &Hinge3d) -> impl Spawn + use<> {
    let body = Body3d::dynamic().mass(25);
    let shape = Collider3d::cuboid(1, 2, 0.05);
    (Transform3d::at(0, 1.02, 0), body, shape, *hinge)
}

#[test]
fn a_sprung_door_is_pushed_open_and_shuts_itself() -> Result {
    let mut game = yard();
    let hinge_of_it = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP).springs_to(Angle::ZERO, 0.5);
    let hinge_of_it = hinge_of_it.stops(Angle::degrees(-100), Angle::degrees(100));
    let door = game.spawn(door(&hinge_of_it))?;
    game.step_ticks(60)?;
    assert!(asleep(&game, door), "a shut door does not sleep");
    let mut pushed = game.get::<Body3d>(door)?;
    pushed.impulse_at(vec3(0, 0, -45), vec3(0.4, 1.2, 0));
    game.set(door, pushed)?;
    let (mut widest, mut fastest) = (Num::ZERO, Num::ZERO);
    for _ in 0..360 {
        game.step()?;
        let hinge = hinge(&game, door);
        widest = widest.max(hinge.degrees());
        fastest = fastest.max(hinge.speed());
    }
    assert!(widest > 30 && widest < 100, "it opens {widest:?} degrees");
    assert!(fastest > 0.1, "{fastest:?} turns a second");
    let rests = hinge(&game, door).degrees();
    assert!(rests.abs() < 0.5, "it stands {rests:?} degrees open");
    assert!(asleep(&game, door));
    Ok(())
}

/// A door has one hinge, and an entity with no body has the other.
#[test]
fn two_hinges_on_a_door_read_the_same() -> Result {
    let mut game = yard();
    let upper = Hinge3d::new(vec3(-0.5, 0.8, 0), Vec3::UP);
    let door = game.spawn(door(&upper))?;
    let lower = Hinge3d::new(vec3(-0.5, -0.8, 0), Vec3::UP).of(door);
    let lower = game.spawn((Transform3d::ORIGIN, lower))?;
    let mut pushed = game.get::<Body3d>(door)?;
    pushed.impulse_at(vec3(0, 0, -10), vec3(0.4, 1.02, 0));
    game.set(door, pushed)?;
    game.step_ticks(1200)?;
    let turned = hinge(&game, door).degrees();
    assert!(turned.abs() > 5, "it turned {turned:?} degrees");
    for entity in [door, lower] {
        let load = hinge(&game, entity).load();
        assert!((load - 144).abs() < 1, "{load:?} N");
    }
    Ok(())
}

/// The cabin stands elsewhere and has grown to twice its size.
#[test]
fn a_door_that_belongs_to_a_cabin_swings_as_one_that_stands_alone() -> Result {
    let mut game = yard();
    let sprung = |at| Hinge3d::new(at, Vec3::UP).springs_to(Angle::ZERO, 0.5);
    let alone = game.spawn(door(&sprung(vec3(-0.5, 0, 0))))?;
    let half = (
        Transform3d::ORIGIN,
        Body3d::dynamic().mass(25),
        Collider3d::cuboid(0.5, 1, 0.025),
        sprung(vec3(-0.25, 0, 0)),
    );
    let owned = game.run(move |mut entities: Entities<'_>| {
        let cabin = entities.spawn((Transform3d::at(10, 0, 0).scaled(2), Model::cuboid(1, 1, 1)));
        let owned = entities.spawn(half);
        let place = Transform3d::at(0, 0.51, 0);
        entities.attach(owned).to(cabin).keep_local(place);
        owned
    })?;
    game.step()?;
    for door in [alone, owned] {
        let mut pushed = game.get::<Body3d>(door)?;
        pushed.impulse(vec3(0, 0, -60));
        game.set(door, pushed)?;
    }
    let mut widest = Num::ZERO;
    for _ in 0..360 {
        game.step()?;
        let [one, other] = [alone, owned].map(|door| hinge(&game, door));
        assert!((one.degrees() - other.degrees()).abs() < 0.1);
        widest = widest.max(other.degrees().abs());
    }
    assert!(widest > 10, "it opens {widest:?} degrees");
    assert!(asleep(&game, alone) && asleep(&game, owned));
    Ok(())
}

#[test]
fn a_lid_opens_as_far_as_its_stops_say() -> Result {
    let mut game = yard();
    let across = vec3(1, 0, 0);
    for (low, high) in [(0, 270), (-90, 45)] {
        let hinge_of_it = Hinge3d::new(Vec3::ZERO, across)
            .stops(Angle::degrees(low), Angle::degrees(high))
            .motor(50);
        let bar = Body3d::dynamic().mass(1).gravity_scale(0);
        let place = Transform3d::at(low, 5, 0);
        let bar = game.spawn((place, bar, Collider3d::sphere(0.2), hinge_of_it))?;
        for (speed, stop) in [(1, high), (-1, low)] {
            let mut told = hinge(&game, bar);
            told.turn_at(speed);
            game.set(bar, told)?;
            game.step_ticks(90)?;
            let stands = hinge(&game, bar).degrees();
            assert!((stands - stop).abs() < 1, "{stands:?} and not {stop}");
        }
    }
    Ok(())
}

/// The book's chain, crane and bridge.
mod works {
    use thrum::prelude::*;

    #[derive(Component)]
    pub(super) struct Jib;
    #[derive(Component)]
    pub(super) struct Bridge;
    #[derive(Component)]
    pub(super) struct Link;
    #[derive(Resource, Default)]
    pub(super) struct Works {
        pub(super) swing: Num,
        pub(super) winch: Num,
        pub(super) raised: bool,
    }

    pub(super) fn build(mut entities: Entities<'_>) {
        let mut above: Option<Entity> = None;
        for link in 0..12 {
            let place = Transform3d::at(6, num(5.0) - Num::from(link) * num(0.2), 0);
            let body = Body3d::dynamic().mass(2);
            let hold = Ball3d::new(vec3(0, 0.1, 0)).to(above);
            above = Some(entities.spawn((place, body, Collider3d::capsule(0.03, 0.2), hold, Link)));
        }
        let turning = Hinge3d::new(vec3(0, 0, 4), Vec3::UP).motor(20_000);
        let (arm, shape) = (
            Body3d::dynamic().mass(900),
            Collider3d::cuboid(0.4, 0.4, 10),
        );
        let jib = entities.spawn((Transform3d::at(-6, 8, 0), arm, shape, turning, Jib));
        let (hook, shape) = (Body3d::dynamic().mass(80), Collider3d::sphere(0.25));
        let line = Tether3d::new(vec3(0, 0.25, 0), 4).to_point(jib, vec3(0, 0, -5));
        entities.spawn((Transform3d::at(-6, 3.75, -5), hook, shape, line));
        let (deck, shape) = (Body3d::dynamic().mass(2000), Collider3d::cuboid(4, 0.3, 6));
        let hinge = Hinge3d::new(vec3(0, 0, 3), vec3(1, 0, 0)).motor(90_000);
        let hinge = hinge.stops(Angle::ZERO, Angle::degrees(80));
        entities.spawn((Transform3d::at(0, 0.5, -3), deck, shape, hinge, Bridge));
    }

    pub(super) fn work(
        works: Res<'_, Works>,
        mut jibs: Query<'_, &mut Hinge3d, With<Jib>>,
        mut lines: Query<'_, &mut Tether3d>,
        tick: Tick,
    ) {
        for jib in &mut jibs {
            jib.turn_at(works.swing * num(0.05));
        }
        for line in &mut lines {
            line.set_length((line.length() + works.winch * tick.dt()).clamp(1, 7));
        }
    }

    pub(super) fn raise(works: Res<'_, Works>, mut bridges: Query<'_, &mut Hinge3d, With<Bridge>>) {
        for hinge in &mut bridges {
            let up = if works.raised { 80 } else { 0 };
            hinge.turn_to(Angle::degrees(up), 0.02);
        }
    }

    /// What broke since the game began.
    #[derive(Resource, Default)]
    pub(super) struct Snapped(pub(super) List<Broke3d, 8>);

    pub(super) fn listen(broken: Events<'_, Broke3d>, mut snapped: ResMut<'_, Snapped>) {
        for &joint in broken.read() {
            snapped.0.push(joint);
        }
    }

    /// Somebody at the levers, who changes their mind about once a second.
    pub(super) fn hand(mut works: ResMut<'_, Works>, mut random: Random) {
        if random.below(60) == 0 {
            works.swing = Num::from(random.below(3)) - 1;
            works.winch = Num::from(random.below(3)) - 1;
            if random.below(4) == 0 {
                works.raised = !works.raised;
            }
        }
    }
}

fn worked() -> Game {
    works_in(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.on_enter(works::build);
        let work = (works::hand, works::work, works::raise);
        scene.rules((work, physics3d::step, listen));
    })
}

fn works_in(scene: fn(&mut Scene)) -> Game {
    Game::new("Works")
        .add(RulesModule::declared(
            module_path!(),
            "crate::joints3d::works",
            Some("works"),
            None,
            (None, None, "it", None),
        ))
        .resource(Snapped::default())
        .resource(works::Works::default())
        .component::<works::Link>()
        .scene(scene)
}

#[test]
fn a_crane_and_a_bridge_are_worked_and_nothing_breaks() -> Result {
    let mut game = worked().test()?;
    game.step()?;
    let [jib] = game.find::<With<works::Jib>>()[..] else {
        panic!("one jib")
    };
    let [bridge] = game.find::<With<works::Bridge>>()[..] else {
        panic!("one bridge")
    };
    let [hook] = game.find::<With<Tether3d>>()[..] else {
        panic!("one hook")
    };
    let links = game.find::<With<works::Link>>();
    let (mut highest, mut swung) = (Num::ZERO, Num::ZERO);
    for tick in 0..1800 {
        game.step()?;
        let line = game.get::<Tether3d>(hook)?;
        let tip = game.get::<Transform3d>(jib)?;
        let tip = tip.position + tip.rotation.rotate(vec3(0, 0, -5));
        let top = game.get::<Transform3d>(hook)?;
        let top = top.position + top.rotation.rotate(vec3(0, 0.25, 0));
        let over = tip.distance(top) - line.length();
        assert!(over < 0.01, "the line is {over:?} m over at tick {tick}");
        let stands = hinge(&game, bridge).degrees();
        assert!(
            stands > -0.5 && stands < 80.5,
            "the bridge is at {stands:?}"
        );
        highest = highest.max(stands);
        swung = swung.max(hinge(&game, jib).degrees().abs());
    }
    assert!(highest > 40 && swung > 10, "{highest:?} and {swung:?}");
    assert_eq!(snapped(&game), []);
    // Nobody touched the chain.
    assert!(links.iter().all(|&link| asleep(&game, link)));
    let mut most = Num::ZERO;
    for &link in &links {
        most = most.max(game.get::<Ball3d>(link)?.load());
    }
    assert!((most - num(12.0 * 2.0 * 9.81)).abs() < 1, "{most:?} N");
    Ok(())
}

/// However long the winch ran, a crane that is let be comes to rest with what hangs on it.
#[test]
fn a_crane_that_is_let_be_sleeps() -> Result {
    let mut game = works_in(|scene| {
        scene.on_enter(works::build);
        scene.rules((works::work, works::raise, physics3d::step, listen));
    })
    .test()?;
    game.step()?;
    let jib = game.find::<With<works::Jib>>()[0];
    let hook = game.find::<With<Tether3d>>()[0];
    // Out for a second and a half, then out and back in, and in and back out.
    for levers in [&[(1, 90)][..], &[(1, 75), (-1, 30)], &[(-1, 95), (1, 30)]] {
        for &(winch, ticks) in levers {
            let winch = Num::from(winch);
            game.set_resource(works::Works {
                winch,
                ..Default::default()
            })?;
            game.step_ticks(ticks)?;
        }
        game.set_resource(works::Works::default())?;
        let mut waited = 0;
        while !(asleep(&game, jib) && asleep(&game, hook)) {
            game.step()?;
            waited += 1;
            assert!(waited < 600, "awake ten seconds after {levers:?}");
        }
    }
    Ok(())
}

#[test]
fn a_crane_at_work_replays_after_a_save_and_a_rewind() -> Result {
    let mut game = worked().test()?;
    game.step_ticks(200)?;
    game.start_recording()?;
    let mut digests = Vec::new();
    for _ in 0..90 {
        game.step()?;
        digests.push(game.digest());
    }
    let run = game.finish_recording().expect("a recording");
    game.rewind(60)?;
    assert_eq!(game.digest(), digests[29]);
    for &digest in &digests[30..] {
        game.step()?;
        assert_eq!(game.digest(), digest);
    }
    assert_eq!(worked().play_run(run)?.digest(), digests[89]);
    Ok(())
}

fn lamp() -> impl Spawn {
    let hook = Ball3d::new(vec3(0, 0.4, 0)).breaks_at(1_500);
    let body = Body3d::dynamic().mass(12);
    (
        Transform3d::at(0, 4, 0),
        body,
        Collider3d::sphere(0.4),
        hook,
    )
}

#[test]
fn a_lamp_is_torn_off_says_so_and_is_hung_again() -> Result {
    let mut game = yard();
    let lamp = game.spawn(lamp())?;
    game.step_ticks(60)?;
    let ball = |game: &TestGame| game.get::<Ball3d>(lamp).expect("a ball");
    let load = ball(&game).load();
    assert!((load - 118).abs() < 1, "{load:?} N");
    let mut pulled = game.get::<Body3d>(lamp)?;
    pulled.push(vec3(0, -1_600, 0));
    game.set(lamp, pulled)?;
    game.step()?;
    let [broke] = snapped(&game)[..] else {
        panic!("one joint breaks")
    };
    assert_eq!(broke.entity, lamp);
    assert!(broke.point.distance(vec3(0, 4.4, 0)) < 0.01 && broke.load > 1_500);
    assert!(ball(&game).broken() && ball(&game).load() == 0);
    game.step_ticks(120)?;
    assert!(at(&game, lamp).y < 0.5, "it hangs on");
    // It holds again from where it is lifted to.
    game.set(lamp, Transform3d::at(2, 3, 0))?;
    let mut mended = ball(&game);
    mended.mend();
    game.set(lamp, mended)?;
    for _ in 0..60 {
        game.step()?;
    }
    let hangs = at(&game, lamp).distance(vec3(2, 3.4, 0));
    assert!(
        (hangs - num(0.4)).abs() < 0.001,
        "{hangs:?} m from its hook"
    );
    assert!(!ball(&game).broken());
    assert_eq!(snapped(&game).len(), 1);
    Ok(())
}

#[test]
fn a_joint_needs_a_body_and_breaks_when_it_loses_one() -> Result {
    let mut game = yard();
    let post = game.spawn((
        Transform3d::at(0, 3, 0),
        Body3d::fixed(),
        Collider3d::cuboid(0.2, 0.2, 0.2),
    ))?;
    let leash = Tether3d::new(Vec3::ZERO, 2).to(post);
    let dog = Body3d::dynamic().mass(20);
    let dog = game.spawn((
        Transform3d::at(1, 3, 0),
        dog,
        Collider3d::sphere(0.3),
        leash,
    ))?;
    game.step_ticks(90)?;
    let line = game.get::<Tether3d>(dog)?;
    assert!(line.taut());
    let far = at(&game, dog).distance(at(&game, post));
    assert!(far < 2.01, "{far:?} m from the middle of the post");
    game.despawn(post)?;
    game.step()?;
    let [broke] = snapped(&game)[..] else {
        panic!("one joint breaks")
    };
    assert!(broke.entity == dog && broke.load == 0);

    // One that never had a body to hold on to is a mistake, and the game stops with its name.
    let mark = game.spawn((Transform3d::ORIGIN,))?;
    let nailed = Weld3d::new().to(mark);
    let bad = game.spawn((
        Transform3d::at(5, 3, 0),
        Body3d::dynamic(),
        Collider3d::sphere(0.3),
        nailed,
    ))?;
    let error = game.step().expect_err("refused").to_string();
    for word in [
        "T0252",
        &format!("entity {bad}"),
        "Weld3d",
        &format!("entity {mark}, which has no Body3d"),
        "`to` names",
    ] {
        assert!(error.contains(word), "{word}: {error}");
    }
    Ok(())
}

#[test]
fn a_lift_goes_where_it_is_told_and_carries() -> Result {
    let mut game = yard();
    let runner = Slide3d::new(Vec3::ZERO, Vec3::UP).stops(0, 3).motor(20_000);
    let lift = game.spawn((
        Transform3d::at(0, 0.5, 0),
        Body3d::dynamic().mass(100),
        Collider3d::cuboid(2, 0.2, 2),
        runner,
    ))?;
    let load = game.spawn((
        Transform3d::at(0.7, 0.85, 0),
        Body3d::dynamic().mass(200),
        Collider3d::cuboid(0.5, 0.5, 0.5),
    ))?;
    for goal in [num(2.5), num(0.5)] {
        let mut told = game.get::<Slide3d>(lift)?;
        told.move_to(goal, 1.5);
        game.set(lift, told)?;
        game.step_ticks(180)?;
        let stands = game.get::<Slide3d>(lift)?.metres();
        assert!((stands - goal).abs() < 0.01, "{stands:?} and not {goal:?}");
        let carried = at(&game, load).y - goal;
        assert!((carried - num(0.85)).abs() < 0.01, "{carried:?}");
        assert!(asleep(&game, lift) && asleep(&game, load));
    }
    Ok(())
}

/// What swings comes to rest straight down, and not in the air where its swing turns.
#[test]
fn a_hook_and_a_chain_hang_straight_when_they_sleep() -> Result {
    let mut game = yard();
    let (body, shape) = (Body3d::dynamic().mass(80), Collider3d::sphere(0.25));
    let line = Tether3d::new(vec3(0, 0.25, 0), 4).to_world(vec3(0, 9, 0));
    let hook = game.spawn((Transform3d::at(1, 5, 0), body, shape, line))?;
    let mut above: Option<Entity> = None;
    for link in 0..12 {
        let down = Num::from(link) * num(0.2);
        let body = Body3d::dynamic().mass(2).moving(vec3(down, 0, 0));
        let hold = Ball3d::new(vec3(0, 0.1, 0)).to(above);
        let shape = Collider3d::capsule(0.03, 0.2);
        above = Some(game.spawn((Transform3d::at(9, num(8.9) - down, 0), body, shape, hold))?);
    }
    let link = above.expect("a link");
    for (hung, x, within) in [(link, 9, 20), (hook, 0, 40)] {
        let mut seconds = 0;
        while !asleep(&game, hung) {
            game.step_ticks(60)?;
            seconds += 1;
            assert!(seconds <= within, "it swings on after {within} seconds");
        }
        let off = (at(&game, hung).x - x).abs();
        assert!(off < 0.03, "it sleeps {off:?} m off");
    }
    Ok(())
}

/// What `thrum mcp`'s resource tool shows of a scene's joints: the most loaded first.
#[cfg(feature = "dev")]
#[test]
fn the_resource_tool_lists_what_joints_carry() -> Result {
    use thrum::Data;

    let mut game = yard();
    let lamp = game.spawn(lamp())?;
    let heavy = game.spawn((
        Transform3d::at(3, 4, 0),
        Body3d::dynamic().mass(50),
        Collider3d::sphere(0.4),
        Weld3d::new(),
    ))?;
    game.step_ticks(60)?;
    let seen = game.resource::<physics3d::PhysicsContacts3d>()?.dev_read();
    let joints = &seen["joints"];
    assert_eq!(joints["holding"], 2, "{seen}");
    let name = |entity: Entity| {
        let id = entity.dev_read()["0"].as_u64().expect("an identity");
        serde_json::Value::from(format!("{id:032x}"))
    };
    let [first, second] = [0, 1].map(|at| &joints["most_loaded"][at]);
    assert_eq!(
        (&first["joint"], &first["entity"]),
        (&"Weld3d".into(), &name(heavy))
    );
    assert_eq!(
        (&second["joint"], &second["entity"]),
        (&"Ball3d".into(), &name(lamp))
    );
    assert_eq!(second["to"], "world");
    assert!((second["load"].as_f64().expect("a load") - 117.7).abs() < 0.5);
    assert!((second["breaks_at"].as_f64().expect("a load") - 1_500.0).abs() < 0.5);
    Ok(())
}
