//! People walk: cooked from their glTF, moved by a rule and read as a test reads them, with no
//! window. They are the template's person and two with the traits of common free packs.
#![expect(
    clippy::needless_pass_by_value,
    reason = "rules and frame functions take their parameters by value"
)]
use std::{collections::BTreeSet, sync::LazyLock};

use thrum::{FigureLook, RulesModule, TestGame, prelude::*};
use thrum_asset::Profile;
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

use rules::{Walk, Walker, yard};

mod acts;
mod arms;
mod falls;
#[cfg(debug_assertions)]
mod kept;
mod people;
mod rides;
mod turns;

pub(super) mod rules {
    use thrum::prelude::*;

    pub(super) const GROUND: Layer = Layer::new("ground");
    const PEOPLE: Layer = Layer::new("people");
    pub(crate) const PERSON: ModelAsset =
        ModelAsset::new("person", [-0.31, 0.0, -0.22], [0.31, 1.72, 0.29]);
    pub(super) const SPEED: Num = num(5.0);

    #[derive(Actions)]
    pub(crate) struct Walk {
        #[bind(Keys::WASD, Pad::LEFT_STICK)]
        pub(crate) go: Stick,
        #[bind(Key::Space, Pad::SOUTH)]
        pub(crate) jump: Button,
        /// Be elsewhere at once.
        #[bind(Key::H)]
        pub(crate) hop: Button,
        /// Look ahead whichever way it goes.
        #[bind(Key::G)]
        pub(crate) aim: Button,
    }

    #[derive(Component, Default)]
    pub(crate) struct Walker {
        velocity: Vec3,
        on_floor: bool,
    }

    /// Open ground, a ramp away from the start and a flight of steps to its right.
    pub(super) fn yard(scene: &mut Scene) {
        ground(scene);
        scene.players().spawn(hero).control(walk);
    }

    fn ground(scene: &mut Scene) {
        scene.ground(Ground::flat().on(GROUND));
        scene.camera(Camera3d::orbiting_my_character());
        scene.on_enter(build);
    }

    /// Whose hand a thing is to go to, or that it is to leave the one it is in.
    #[derive(Component, Default)]
    pub(super) struct Orders {
        pub(super) to: Option<Entity>,
        pub(super) drop: bool,
    }

    /// The yard, with somebody who hands things over.
    pub(super) fn stage(scene: &mut Scene) {
        yard(scene);
        scene.rules(serve);
    }

    fn serve(mut things: Query<'_, (Entity, &mut Orders)>, mut entities: Entities<'_>) {
        for (thing, orders) in &mut things {
            if let Some(hand) = orders.to.take() {
                let hand = entities.attach(thing).to(hand);
                hand.keep_local(Transform3d::ORIGIN);
            }
            if std::mem::take(&mut orders.drop) {
                entities.detach(thing).keep_world();
            }
        }
    }

    /// Something thrown at somebody, that lands in the next tick.
    #[derive(Component)]
    pub(super) struct Thrown {
        pub(super) who: Entity,
        pub(super) push: Vec3,
    }

    #[derive(Event)]
    pub(super) struct Struck {
        pub(super) who: Entity,
        pub(super) push: Vec3,
    }

    pub(super) const METAL: Layer = Layer::new("metal");

    thread_local! {
        /// Every foot that a picture's functions were given.
        pub(super) static STEPS: std::cell::RefCell<Vec<thrum::Footstep>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    /// The yard with a metal plate behind the start, and pictures that show blows and note steps.
    pub(super) fn range(scene: &mut Scene) {
        yard(scene);
        scene.on_enter(lay);
        scene.rules(land);
        scene.each_frame(show);
    }

    fn land(
        blows: Query<'_, (Entity, &Thrown)>,
        mut entities: Entities<'_>,
        mut landed: Emit<'_, Struck>,
    ) {
        for (thrown, blow) in &blows {
            let Thrown { who, push } = *blow;
            landed.send(Struck { who, push });
            entities.despawn(thrown);
        }
    }

    fn lay(mut level: LevelMut3d<'_>) {
        let plate = Model::cuboid(6, 0.02, 2).standing();
        level.add(plate, vec3(0, 0, 3), METAL);
    }

    fn show(blows: Events<'_, Struck>, mut shown: Shown<'_, Model>, steps: Footsteps) {
        for blow in blows.read() {
            shown.of(blow.who).flinch(blow.push);
        }
        STEPS.with_borrow_mut(|all| all.extend(steps.read().copied()));
    }

    /// What somebody is to do on the ground.
    #[derive(Component, Default)]
    pub(super) struct Trip {
        /// Strike the chest this hard.
        pub(super) push: Option<Vec3>,
        pub(super) rise: bool,
    }

    /// The yard, for somebody who can fall.
    pub(super) fn hall(scene: &mut Scene) {
        ground(scene);
        scene.players().spawn(faller).control(walk_when_up);
        scene.physics3d(Physics3d::default());
        scene.rules((trip, physics3d::step));
    }

    fn faller(joined: Joined) -> impl Spawn {
        let (at, body, walker, model, figure) = person(joined);
        let falls = Ragdoll::new(super::art::r#person::LIMBS);
        (at, body, walker, model, figure, falls, Trip::default())
    }

    fn walk_when_up(
        at: &mut Transform3d,
        walker: &mut Walker,
        shape: &Collider3d,
        body: &Ragdoll,
        go: &Walk,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        if body.is_up() {
            walk(at, walker, shape, go, level, tick);
        } else {
            walker.velocity = Vec3::ZERO;
        }
    }

    fn trip(mut people: Query<'_, (&Transform3d, &Walker, &mut Trip, &mut Ragdoll)>) {
        for (at, walker, trip, body) in &mut people {
            if let Some(push) = trip.push.take() {
                body.fall(walker.velocity);
                body.push(at.position + Vec3::UP * num(1.3), push);
            }
            if std::mem::take(&mut trip.rise) {
                body.rise();
            }
        }
    }

    fn build(mut level: LevelMut3d<'_>) {
        let ramp = Transform3d::at(0, 0.9, -4).facing(vec3(0, 0.34, -0.94));
        level.add(Model::cuboid(4, 0.4, 10), ramp, GROUND);
        for step in 1..=6 {
            let height = num(0.2) * step;
            let block = Model::cuboid(4, height, 4).standing();
            level.add(block, vec3(num(8.0) + num(0.4) * step, 0, 0), GROUND);
        }
    }

    fn hero(joined: Joined) -> impl Spawn {
        person(joined)
    }

    fn person(joined: Joined) -> (Transform3d, Collider3d, Walker, Model, Figure) {
        let body = Collider3d::capsule(0.35, 1.7).standing().on(PEOPLE);
        let at = Transform3d::at(num(-1.5) * joined.player.index(), 0, 0);
        let figure = Figure::new().on(GROUND);
        (at, body, Walker::default(), Model::new(PERSON), figure)
    }

    fn walk(
        at: &mut Transform3d,
        walker: &mut Walker,
        shape: &Collider3d,
        walk: &Walk,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        let go = vec3(walk.go.x, 0, -walk.go.y);
        if go != Vec3::ZERO && !walk.aim.held {
            at.face(go);
        }
        let run = vec3(walker.velocity.x, 0, walker.velocity.z);
        let mut velocity = run + (go * SPEED - run).clamp_length(tick.dt() * 25);
        velocity.y = walker.velocity.y - tick.dt() * 20;
        if walk.jump.pressed && walker.on_floor {
            velocity.y = num(7.0);
        }
        let step = velocity * tick.dt();
        let moved = level.move_shape(at.position, shape, step).on(GROUND);
        walker.velocity = moved.slide(velocity);
        walker.on_floor = moved.on_floor();
        at.follow(&moved);
        if walk.hop.pressed {
            at.teleport(vec3(at.position.x - 40, 0, at.position.z));
        }
    }
}

#[path = "../templates/3d/src/art.rs"]
#[expect(
    dead_code,
    unreachable_pub,
    reason = "a catalog is a module of a game, and here it is one of a test"
)]
mod art;

/// The person that the third-person template brings and those of `tests/fixtures/people`, cooked
/// once for each test's process. Nothing drops a static, so the folder has an owner that outlives it.
struct Cooked {
    catalog: &'static str,
    store: &'static str,
    _scratch: Scratch,
}

static COOKED: LazyLock<Cooked> = LazyLock::new(|| {
    let scratch = Scratch::with_runner_cleanup("figures");
    let source = scratch.join("assets");
    std::fs::create_dir_all(&source).expect("an asset folder");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let people = root.join("../../tests/fixtures/people");
    for (from, to) in [
        (root.join("templates/3d/assets"), "person.glb"),
        (people.clone(), "mannequin.glb"),
        (people.clone(), "reacher.glb"),
        (people.join("brawler"), "Brawler.glb"),
        (people.join("brawler"), "Brawler.figure.ron"),
        (people.join("brawler"), "Rig_Medium_General.glb"),
        (people.join("brawler"), "Rig_Medium_MovementBasic.glb"),
    ] {
        std::fs::copy(from.join(to), source.join(to)).expect("a person");
    }
    let store = scratch.join("store");
    let mut cooker = Cooker::open(CookConfig {
        source: source.clone(),
        store: store.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("a cooker");
    let report = cooker.cook_all().expect("a cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (catalog, _) = thrum_cook::sdk_catalog(&source).expect("a catalog");
    thrum::__derive::link_figures();
    thrum::__derive::link_cloths();
    Cooked {
        catalog: catalog.leak(),
        store: store.to_str().expect("a path in words").to_owned().leak(),
        _scratch: scratch,
    }
});

/// The rules of a module of this program, with the people cooked.
fn with_people(module: &'static str, path: &'static str) -> RulesModule {
    let build = (Some(COOKED.catalog), None, "figures", Some(COOKED.store));
    RulesModule::declared(module, path, None, None, build)
}

const fn module() -> &'static str {
    module_path!()
}

pub(super) fn game() -> Game {
    let rules = with_people(module(), "crate::figures::rules");
    Game::new("Yard").add(rules).scene(yard)
}

/// What a walk showed.
#[derive(Default)]
struct Seen {
    clips: BTreeSet<String>,
    jumped: bool,
    /// Where each foot last came down, and where the body was then.
    prints: [Option<([f32; 2], [f32; 2])>; 2],
    down: [bool; 2],
    steps: usize,
}

fn flat([x, _, z]: [f32; 3]) -> [f32; 2] {
    [x, z]
}

fn from([x, z]: [f32; 2], to: [f32; 2]) -> [f32; 2] {
    [to[0] - x, to[1] - z]
}

fn away(a: [f32; 2], b: [f32; 2]) -> f32 {
    dot(from(a, b), from(a, b)).sqrt()
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

impl Seen {
    /// Check one picture of a figure whose body is at `body`.
    fn check(&mut self, look: &FigureLook, body: [f32; 2], when: &str) {
        let mut places = look.feet.iter().flat_map(|foot| foot.place);
        assert!(places.all(f32::is_finite), "{when}: it is lost: {look:?}");
        for foot in look.planted() {
            assert!(foot.slide < 0.01, "{when}: a foot slid: {look:?}");
            assert!(foot.gap.abs() < 0.02, "{when}: a foot is off: {look:?}");
        }
        let feet = self.prints.iter_mut().zip(&mut self.down);
        for ((print, down), foot) in feet.zip(&look.feet) {
            let here = flat(foot.place);
            let stood = std::mem::replace(down, foot.planted);
            let landed = foot.planted && !stood;
            if !landed || print.is_some_and(|(last, _)| away(last, here) < 0.02) {
                continue;
            }
            if let Some((last, body_then)) = print.replace((here, body)) {
                self.steps += 1;
                let went = away(body_then, body);
                let along = dot(from(last, here), from(body_then, body)) / went.max(1e-6);
                assert!(
                    went < 0.3 || along > 0.0,
                    "{when}: a step back of {along} m"
                );
            }
        }
        self.jumped |= look.in_air;
        self.clips.insert(look.clip.clone());
    }
}

/// Go where `stick` says at each tick, and check two pictures of each.
fn walk(
    game: &mut TestGame,
    ticks: u16,
    stick: impl Fn(u16) -> Vec2,
) -> Result<(Seen, FigureLook)> {
    let hero = game.single::<With<Walker>>()?;
    let mut seen = Seen::default();
    let mut last = None;
    for tick in 0..ticks {
        game.steer(Walk::GO, stick(tick));
        game.step()?;
        let body = flat(game.get::<Transform3d>(hero)?.position.f32());
        for half in ["start", "end"] {
            game.screen().advance(seconds(1.0 / 120.0))?;
            let look = game.screen().figure(hero).expect("the person walks");
            seen.check(&look, body, &format!("tick {tick}, {half}"));
            last = Some(look);
        }
    }
    Ok((seen, last.expect("a picture")))
}

#[test]
fn a_person_turns_hard_and_never_skates() -> Result {
    let mut game = game().test()?;
    let ways = [vec2(0, 1), vec2(1, 0), vec2(-1, -1), vec2(0, 0)];
    let (seen, last) = walk(&mut game, 300, |tick| ways[usize::from(tick / 60).min(3)])?;
    assert!(seen.clips.contains("Run") && seen.clips.contains("Idle"));
    assert!(seen.steps > 8, "{} steps", seen.steps);
    assert_eq!((last.clip.as_str(), last.planted().count()), ("Idle", 2));
    assert!(last.speed < 0.01);
    Ok(())
}

/// Wherever in its stride the body was, it stands still on both feet within a second.
#[test]
fn a_stop_from_a_run_leaves_no_leg_hanging() -> Result {
    for running in [60, 65, 70, 75, 80] {
        let mut game = game().test()?;
        walk(&mut game, running, |_| vec2(0, 1))?;
        // It takes 12 ticks to brake.
        walk(&mut game, 12, |_| Vec2::ZERO)?;
        let mut settled = 0;
        for tick in 1..=90 {
            let (_, look) = walk(&mut game, 1, |_| Vec2::ZERO)?;
            if look.planted().count() < 2 {
                settled = tick;
            }
        }
        assert!(settled <= 54, "after {running}: on both feet at {settled}");
    }
    Ok(())
}

#[test]
fn a_person_walks_circles_and_an_eight_and_turns_back() -> Result {
    let mut game = game().test()?;
    let round = |tick: u16, way: f32, speed: f32| {
        let turn = f32::from(tick) / 60.0 * std::f32::consts::TAU / 3.0 * way;
        vec2(num(speed * turn.sin()), num(speed * turn.cos()))
    };
    let (seen, _) = walk(&mut game, 540, |tick| match tick {
        0..180 => round(tick, 1.0, 0.3),
        180..360 => round(tick, -1.0, 1.0),
        360..450 => vec2(num(if tick / 30 % 2 == 0 { 1.0 } else { -1.0 }), 0),
        _ => vec2(0, num(if tick / 45 % 2 == 0 { 0.3 } else { -0.3 })),
    })?;
    assert!(seen.clips.contains("Walk") && seen.clips.contains("Run"));
    Ok(())
}

#[test]
fn feet_stand_on_a_slope_and_on_steps() -> Result {
    let mut game = game().test()?;
    // Up the ramp and over its end, and up the steps.
    let up = |game: &mut TestGame, way: Vec2| -> Result<f32> {
        walk(game, 200, |tick| {
            if tick < 170 {
                way * num(0.3)
            } else {
                Vec2::ZERO
            }
        })?;
        let hero = game.single::<With<Walker>>()?;
        Ok(game.get::<Transform3d>(hero)?.position.y.f32())
    };
    assert!(up(&mut game, vec2(0, 1))? > 0.3);
    let mut game = self::game().test()?;
    walk(&mut game, 80, |_| vec2(num(1.0), 0))?;
    assert!(up(&mut game, vec2(1, 0))? > 0.7);
    Ok(())
}

#[test]
fn a_person_jumps_and_lands_on_its_feet() -> Result {
    let mut game = game().test()?;
    walk(&mut game, 30, |_| vec2(-1, 0))?;
    game.press(Walk::JUMP);
    let (seen, last) = walk(&mut game, 90, |_| vec2(-1, 0))?;
    assert!(seen.jumped && !last.in_air);
    Ok(())
}

#[test]
fn a_picture_depends_on_the_ticks_and_not_on_how_many_were_drawn() -> Result {
    let looks = [1, 4].map(|every| -> Result<FigureLook> {
        let mut game = game().test()?;
        let hero = game.single::<With<Walker>>()?;
        for tick in 0..96 {
            let way = if tick < 48 { vec2(0, 1) } else { vec2(-1, 0) };
            game.steer(Walk::GO, way);
            game.step()?;
            if tick % every == every - 1 {
                game.screen().picture(true)?;
            }
        }
        Ok(game.screen().figure(hero).expect("the person walks"))
    });
    let [often, seldom] = looks;
    let (often, seldom) = (often?, seldom?);
    assert_eq!(often.clip, seldom.clip);
    for (a, b) in often.feet.iter().zip(&seldom.feet) {
        assert_eq!((a.planted, a.place), (b.planted, b.place));
    }
    Ok(())
}

/// A match drops the ticks that a reconnecting screen was away for.
#[test]
fn a_second_player_sees_the_first_walk_through_dropped_ticks() -> Result {
    let shared = || game().multiplayer(Multiplayer::players(1..=2));
    let mut table = TestMatch::new(shared)?;
    let guest = table.join(Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(0.5))?;
    let own = table.peer(guest).my_character()?;
    let first = table.host().my_character()?;
    let (mut seen, mut mine) = (Seen::default(), Seen::default());
    for tick in 0..240_u16 {
        let way = if tick / 80 == 1 {
            vec2(1, 0)
        } else {
            vec2(0, 1)
        };
        table.host().steer(Walk::GO, way * num(0.3));
        table.peer(guest).steer(Walk::GO, -way);
        match tick {
            120 => table.disconnect(guest),
            128 => table.reconnect(guest)?,
            _ => {}
        }
        table.step_for(seconds(1.0 / 60.0))?;
        let screen = table.peer(guest);
        screen.screen().advance(seconds(1.0 / 60.0))?;
        for (who, seen) in [(first, &mut seen), (own, &mut mine)] {
            let Some(pose) = screen.screen().model_pose(who) else {
                continue;
            };
            // Its own person hurries after the match, and what carries it there carries its feet.
            if who == own && (128..156).contains(&tick) {
                continue;
            }
            let look = screen.screen().figure(who);
            let look = look.unwrap_or_else(|| panic!("tick {tick}: no body for {who:?}"));
            seen.check(&look, flat(pose.position), &format!("tick {tick}"));
        }
    }
    assert!(
        seen.clips.contains("Walk") && seen.steps > 4,
        "{}",
        seen.steps
    );
    assert!(
        mine.clips.contains("Run") && mine.steps > 4,
        "{}",
        mine.steps
    );
    Ok(())
}

fn boxed(scene: &mut Scene) {
    scene.camera(Camera3d::looking_at([1.0, 3.0, 6.0], [1.0, 0.5, 0.0]));
    scene.on_enter(|mut entities: Entities<'_>| {
        for x in [0, 2] {
            entities.spawn((
                Transform3d::at(x, 0, 0),
                Model::cuboid(1, 1, 1),
                Figure::new(),
            ));
        }
    });
}

#[test]
fn a_model_that_cannot_walk_is_said_once() -> Result {
    let mut game = Game::new("Box").scene(boxed).test()?;
    game.step_for(seconds(0.1))?;
    let screen = game.screen();
    let told: Vec<_> = screen
        .diagnostics()
        .iter()
        .filter(|line| line.contains("T0624"))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    Ok(())
}

/// A shape turns with the rules at once, whichever way the person went before.
#[test]
fn a_person_who_becomes_a_box_leaves_no_body_behind() -> Result {
    let mut game = game().test()?;
    let hero = game.single::<With<Walker>>()?;
    walk(&mut game, 60, |_| vec2(0, 1))?;
    game.set(hero, Model::cuboid(1, 1, 2))?;
    for tick in 0..40 {
        let ways = [vec2(1, 0), Vec2::ZERO];
        game.steer(Walk::GO, ways[usize::from(tick > 3)]);
        game.step()?;
        game.screen().picture(true)?;
        assert!(game.screen().figure(hero).is_none());
        let shown = game.screen().model_pose(hero).expect("a box").rotation;
        let [x, ..] = shown.forward().f32();
        // The first picture is still of the tick before the turn.
        assert!(tick == 0 || x > 0.999, "it faces {:?}", shown.forward());
    }
    game.set(hero, Model::new(rules::PERSON))?;
    let (seen, _) = walk(&mut game, 60, |_| vec2(1, 0))?;
    assert!(seen.clips.contains("Run"), "{:?}", seen.clips);
    Ok(())
}
