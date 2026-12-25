//! A guard who looks, listens and remembers, through the SDK's public names and with no window.

use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

const GROUND: Layer = Layer::new("ground");
const HEDGE: Layer = Layer::new("hedge");
const CRATES: Layer = Layer::new("crates");
const PEOPLE: Layer = Layer::new("people");
const POST: Mark = Mark::new("post");

#[derive(Component)]
struct Guard;
/// Somebody whom a guard looks for, who goes this fast.
#[derive(Component, Default)]
struct Thief(Vec3);
/// What a guard does that the page's does not: stand where he is, and cry out at every tick what he knows.
#[derive(Component, Default)]
struct Orders {
    stands: bool,
    cries: bool,
}

/// The guard of the book's page.
fn guard(
    mut guards: Query<'_, (&Transform3d, &mut Walker3d, &Senses3d, &Orders), With<Guard>>,
    mut noises: ResMut<'_, Noises3d>,
) {
    for (at, walker, senses, orders) in &mut guards {
        let knows = senses.sees().or(senses.lost()).or(senses.heard());
        if orders.cries
            && let Some(what) = knows
        {
            noises.tell(at.position, 30, what);
        }
        if orders.stands {
        } else if let Some(thief) = senses.sees() {
            walker.run_to(thief);
        } else if let Some(thief) = senses.lost() {
            walker.running().search(thief, 8);
        } else if let Some(noise) = senses.heard() {
            walker.search(noise, 3);
        } else {
            walker.walk_round(POST, seconds(2));
        }
    }
}

fn steal(mut thieves: Query<'_, (&mut Transform3d, &Thief)>, tick: Tick) {
    for (at, thief) in &mut thieves {
        if thief.0 != Vec3::ZERO {
            at.position += thief.0 * tick.dt();
        }
    }
}

/// A wall that is seen, five metres long and across the way from the west to the east.
fn build(mut level: LevelMut3d<'_>) {
    level.add(Model::cuboid(0.4, 3, 5).standing(), Vec3::ZERO, GROUND);
    for post in [vec3(-6, 0, -6), vec3(-6, 0, 6), vec3(-10, 0, 0)] {
        level.set_mark(POST, post);
    }
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((steal, guard, walkers3d::step, physics3d::step));
}

fn open(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.rules((steal, guard, walkers3d::step, physics3d::step));
}

fn new_game(scene: fn(&mut Scene)) -> Game {
    Game::new("Senses")
        .add(RulesModule::declared(
            module_path!(),
            "crate::senses3d",
            Some("rules of the senses"),
            None,
            (None, None, "it", None),
        ))
        .scene(scene)
}

fn started(scene: fn(&mut Scene)) -> TestGame {
    let game = new_game(scene).test_setup().history_ticks(HISTORY).start();
    game.expect("the game starts")
}

const HISTORY: std::num::NonZeroUsize = std::num::NonZeroUsize::new(100).unwrap();

fn body() -> Collider3d {
    Collider3d::capsule(0.35, 1.8).standing()
}

/// A guard at a place who looks toward another.
fn post(game: &mut TestGame, at: Vec3, toward: Vec3, orders: Orders) -> Entity {
    let senses = Senses3d::of(PEOPLE)
        .sight(18, Angle::degrees(110))
        .remembers(seconds(3));
    posted(game, at, toward, orders, &senses)
}

fn posted(game: &mut TestGame, at: Vec3, to: Vec3, orders: Orders, senses: &Senses3d) -> Entity {
    let place = Transform3d::from(at).facing(to - at);
    let walker = Walker3d::new().walks(1.4).runs(4);
    let guard = (place, body(), walker, *senses, orders, Guard);
    game.spawn(guard).expect("a guard")
}

fn stands() -> Orders {
    Orders {
        stands: true,
        ..Orders::default()
    }
}

fn cries() -> Orders {
    Orders {
        stands: true,
        cries: true,
    }
}

fn thief(game: &mut TestGame, at: Vec3, goes: Vec3) -> Entity {
    let thief = (Transform3d::from(at), body().on(PEOPLE), Thief(goes));
    game.spawn(thief).expect("a thief")
}

fn senses(game: &TestGame, who: Entity) -> Senses3d {
    game.get(who).expect("senses")
}

fn at(game: &TestGame, who: Entity) -> Vec3 {
    game.get::<Transform3d>(who).expect("a place").position
}

/// He sees whoever stands in his cone and near enough, and a wall that is seen hides them.
#[test]
fn he_sees_down_his_cone_and_not_through_a_wall() -> Result {
    let looks = |from: Vec3, toward: Vec3, there: Vec3| -> Result<bool> {
        let mut game = started(yard);
        let guard = post(&mut game, from, toward, stands());
        let thief = thief(&mut game, there, Vec3::ZERO);
        game.step_ticks(2)?;
        let seen = senses(&game, guard).sees();
        assert!(seen.is_none_or(|seen| seen.who == Some(thief) && seen.place == there));
        Ok(seen.is_some())
    };
    let guard = vec3(-6, 0, 0);
    let (north, east) = (vec3(-6, 0, -5), vec3(5, 0, 0));
    assert!(looks(guard, north, vec3(-6, 0, -12))?, "straight ahead");
    assert!(looks(guard, north, vec3(-11, 0, -5))?, "45 degrees off");
    assert!(!looks(guard, north, vec3(-12, 0, -2))?, "70 degrees off");
    assert!(!looks(guard, north, vec3(-6, 0, -26))?, "20 m off");
    assert!(looks(guard, north, vec3(-6, 0, 1.4))?, "close behind him");
    assert!(!looks(guard, north, vec3(-6, 0, 2))?, "2 m behind him");
    assert!(!looks(guard, east, vec3(4, 0, 0))?, "behind the wall");
    assert!(looks(guard, east, vec3(4, 0, 6))?, "past its end");
    Ok(())
}

/// What hides: a box nobody sees does not unless its layer is named, and a crate does unless the named
/// layers leave it out.
#[test]
fn a_hedge_hides_when_it_is_named_and_a_crate_when_none_is() -> Result {
    fn plant(mut level: LevelMut3d<'_>) {
        level.add_box(vec3(0, 1.5, 0), vec3(0.4, 3, 5), HEDGE);
    }
    let seen = |hedge: bool, walls: Option<Layer>, chest: bool| -> Result<bool> {
        let mut game = started(open);
        let mut senses = Senses3d::of(PEOPLE);
        if let Some(walls) = walls {
            senses = senses.walls((GROUND, walls));
        }
        let guard = posted(&mut game, vec3(-4, 0, 0), Vec3::ZERO, stands(), &senses);
        thief(&mut game, vec3(4, 0, 0), Vec3::ZERO);
        if hedge {
            game.run(plant)?;
        }
        if chest {
            let solid = Collider3d::cuboid(1, 2, 2).standing().on(CRATES);
            game.spawn((Transform3d::ORIGIN, solid))?;
        }
        game.step_ticks(2)?;
        Ok(self::senses(&game, guard).sees().is_some())
    };
    assert!(seen(true, None, false)?, "an unseen box");
    assert!(!seen(true, Some(HEDGE), false)?, "one whose layer is named");
    assert!(!seen(false, None, true)?, "a crate");
    assert!(seen(false, Some(HEDGE), true)?, "a crate left out");
    assert!(!seen(false, Some(CRATES), true)?, "a crate that is named");
    Ok(())
}

/// He loses whoever goes behind a wall where he was half a second later, and forgets him in time.
#[test]
fn he_remembers_where_somebody_went_and_forgets_him() -> Result {
    let mut game = started(yard);
    let guard = post(&mut game, vec3(-6, 0, 0), vec3(4, 0, 6), stands());
    let thief = thief(&mut game, vec3(3, 0, 6), vec3(0, 0, -4));
    game.step_ticks(2)?;
    let sees = senses(&game, guard).sees().expect("he is in sight");
    assert_eq!(sees.who, Some(thief));
    game.step_until(seconds(3), |game| Ok(senses(game, guard).lost().is_some()))?;
    let gone = at(&game, thief);
    game.step_ticks(60)?;
    let lost = senses(&game, guard).lost().expect("he is remembered");
    let on = (gone.z - lost.place.z, lost.since);
    assert!((1.8..=2.2).contains(&on.0.f32()), "followed for {on:?}");
    assert!(lost.since > seconds(0.9) && senses(&game, guard).sees().is_none());
    game.step_ticks(140)?;
    assert_eq!(senses(&game, guard).lost(), None);
    Ok(())
}

/// A noise carries as far as it is loud, and to better ears farther. Nobody hears himself.
#[test]
fn a_noise_is_heard_as_far_as_it_carries() -> Result {
    let mut game = started(open);
    let ears = |times: Num| Senses3d::of(PEOPLE).hearing(times).remembers(seconds(1));
    let mut hears = |x: i32, times: Num| {
        let place = vec3(x, 0, 0);
        posted(&mut game, place, Vec3::ZERO, stands(), &ears(times))
    };
    let far = [
        hears(-9, num(1.0)),
        hears(-11, num(1.0)),
        hears(-19, num(2.0)),
        hears(-5, num(0.0)),
        hears(0, num(1.0)),
    ];
    game.step()?;
    let heard = |game: &TestGame| far.map(|who| senses(game, who).heard().map(|noise| noise.place));
    let (some, own) = (Some(Vec3::ZERO), far[4]);
    game.run(move |mut noises: ResMut<'_, Noises3d>| noises.make_by(own, Vec3::ZERO, 10))?;
    game.step()?;
    assert_eq!(heard(&game), [some, None, some, None, None], "his own step");
    game.run(|mut noises: ResMut<'_, Noises3d>| noises.make(Vec3::ZERO, 10))?;
    game.step()?;
    assert_eq!(
        heard(&game),
        [some, None, some, None, some],
        "a pebble at his feet"
    );
    game.step_ticks(61)?;
    assert_eq!(senses(&game, far[0]).heard(), None);
    Ok(())
}

/// The guard of the page: he comes to a noise, looks about there until he forgets it, however long the
/// way there took, and goes back to his round.
#[test]
fn a_noise_brings_him_and_then_he_goes_back() -> Result {
    let mut game = started(yard);
    let guard = post(&mut game, vec3(-6, 0, -6), Vec3::ZERO, Orders::default());
    game.step()?;
    let bell = vec3(4, 0, 3);
    game.run(move |mut noises: ResMut<'_, Noises3d>| noises.make(bell, 30))?;
    let near = move |game: &TestGame| at(game, guard).distance(bell) < 0.2;
    game.step_until(seconds(14), move |game| Ok(near(game)))?;
    assert!(
        senses(&game, guard)
            .heard()
            .is_some_and(|noise| noise.since > seconds(6))
    );
    // He looks round within three metres.
    let mut farthest = Num::ZERO;
    while senses(&game, guard).heard().is_some() {
        game.step()?;
        farthest = farthest.max(at(&game, guard).distance(bell));
    }
    assert!((1.0..3.2).contains(&farthest.f32()), "{farthest:?}");
    let post = vec3(-6, 0, -6);
    game.step_until(seconds(14), move |game| {
        Ok(at(game, guard).distance(post) < 0.2)
    })
}

/// He goes from mark to mark in the order they were set, from the nearest, and rests at each.
#[test]
fn a_round_goes_from_mark_to_mark_and_on_where_it_left_off() -> Result {
    let mut game = started(yard);
    let guard = post(
        &mut game,
        vec3(-7, 0, 5),
        vec3(-20, 0, 5),
        Orders::default(),
    );
    let [north, south, west] = [vec3(-6, 0, -6), vec3(-6, 0, 6), vec3(-10, 0, 0)];
    let there = |place: Vec3| {
        move |game: &TestGame| {
            let walker: Walker3d = game.get(guard)?;
            Ok(walker.arrived() && at(game, guard).distance(place) < 0.2)
        }
    };
    game.step_until(seconds(3), there(south))?;
    let faces = |game: &TestGame| {
        let turned = game.get::<Transform3d>(guard).expect("a place").rotation;
        turned.forward()
    };
    let (came, mut turned) = (faces(&game), Num::ONE);
    for _ in 0..115 {
        game.step()?;
        assert!(there(south)(&game)?, "he leaves before he has rested");
        turned = turned.min(faces(&game).dot(came));
    }
    assert!(turned < 0.6, "he does not look about: {turned:?}");
    game.step_until(seconds(7), there(west))?;
    // A noise takes him away, and then he goes on to the mark that was next.
    game.step_ticks(125)?;
    let ear = at(&game, guard);
    game.run(move |mut noises: ResMut<'_, Noises3d>| noises.make(ear + vec3(1.5, 0, 0), 5))?;
    game.step_ticks(2)?;
    assert!(senses(&game, guard).heard().is_some());
    game.step_until(seconds(16), there(north))
}

/// Whoever hears a cry knows where the one is that the caller saw. One who watches for nobody like him
/// hears only the caller.
#[test]
fn a_cry_says_where_somebody_is() -> Result {
    let mut game = started(yard);
    let caller = post(&mut game, vec3(-6, 0, -6), vec3(4, 0, -6), cries());
    let friend = post(&mut game, vec3(-6, 0, 6), vec3(-20, 0, 6), stands());
    let hound = Senses3d::of(CRATES);
    let hound = posted(&mut game, vec3(-8, 0, 6), Vec3::ZERO, stands(), &hound);
    let thief = thief(&mut game, vec3(4, 0, -6), Vec3::ZERO);
    game.step_ticks(3)?;
    let told = senses(&game, friend).lost().expect("he was told");
    assert_eq!((told.who, told.place), (Some(thief), vec3(4, 0, -6)));
    assert!(told.since < seconds(0.1));
    let heard = senses(&game, hound).heard().expect("a cry");
    assert_eq!((heard.who, heard.place), (None, at(&game, caller)));
    assert_eq!(senses(&game, caller).heard(), None);
    Ok(())
}

/// Two who cry out all they know, also what they were told, know the same of a thief whom one of them saw.
/// They forget him as soon as each would alone, and go back to their rounds.
#[test]
fn a_cry_that_goes_round_grows_old() -> Result {
    let mut game = started(yard);
    let goes = || Orders {
        stands: false,
        ..cries()
    };
    let one = post(&mut game, vec3(-6, 0, -6), vec3(-6, 0, 6), goes());
    let other = post(&mut game, vec3(-10, 0, 0), vec3(-20, 0, 0), goes());
    let thief = thief(&mut game, vec3(-1, 0, 0), vec3(0.4, 0, 0));
    game.step_ticks(20)?;
    assert!(senses(&game, one).sees().is_some());
    // Behind the wall, and once nobody follows him any more, far away.
    game.set(thief, Transform3d::at(1, 0, 0))?;
    game.step_ticks(40)?;
    game.set(thief, Transform3d::at(200, 0, 200))?;
    let lost = |game: &TestGame| {
        [one, other].map(|who| {
            senses(game, who)
                .lost()
                .map(|lost| (lost.place, lost.since))
        })
    };
    let [saw, heard] = lost(&game);
    assert_eq!(saw, heard);
    assert!(saw.is_some_and(|(place, _)| place.x > 1.1), "{saw:?}");
    game.step_until(seconds(12), |game| Ok(lost(game) == [None; 2]))?;
    for _ in 0..600 {
        game.step()?;
        assert_eq!(lost(&game), [None; 2]);
    }
    for who in [one, other] {
        assert!(at(&game, who).x < -5, "{:?}", at(&game, who));
    }
    Ok(())
}

/// A noise that is passed on is forgotten as soon as it would be, and does not take the place of a later one.
#[test]
fn a_noise_that_is_passed_on_grows_old() -> Result {
    let mut game = started(open);
    let far = post(&mut game, vec3(-8, 0, 0), vec3(-20, 0, 0), cries());
    let near = post(&mut game, vec3(8, 0, 0), vec3(20, 0, 0), cries());
    game.step()?;
    let (bell, step) = (vec3(0, 0, 6), vec3(10, 0, 0));
    let heard =
        |game: &TestGame| [far, near].map(|who| senses(game, who).heard().map(|noise| noise.place));
    game.run(move |mut noises: ResMut<'_, Noises3d>| noises.make(bell, 30))?;
    game.step_ticks(60)?;
    assert_eq!(heard(&game), [Some(bell); 2]);
    game.run(move |mut noises: ResMut<'_, Noises3d>| noises.make(step, 5))?;
    game.step_ticks(2)?;
    assert_eq!(heard(&game), [Some(step); 2]);
    game.step_ticks(170)?;
    assert_eq!(heard(&game), [Some(step); 2]);
    for _ in 0..60 {
        game.step()?;
        assert!(!heard(&game).contains(&Some(bell)));
    }
    assert_eq!(heard(&game), [None; 2]);
    Ok(())
}

/// Whoever hears of something late forgets it with the others, and one who has forgotten it is not told again.
#[test]
fn old_news_is_not_remembered_anew() -> Result {
    for seen in [true, false] {
        let mut game = started(open);
        let caller = post(&mut game, vec3(-8, 0, 0), Vec3::ZERO, cries());
        let brief = Senses3d::of(PEOPLE).remembers(seconds(1));
        let away = vec3(-20, 0, 4);
        let brief = posted(&mut game, vec3(-8, 0, 4), away, stands(), &brief);
        let late = post(&mut game, vec3(100, 0, 0), vec3(200, 0, 0), stands());
        if seen {
            let thief = thief(&mut game, Vec3::ZERO, Vec3::ZERO);
            game.step_ticks(5)?;
            game.set(thief, Transform3d::at(200, 0, 200))?;
        } else {
            game.step()?;
            game.run(|mut noises: ResMut<'_, Noises3d>| noises.make(Vec3::ZERO, 20))?;
        }
        let since = |game: &TestGame, who: Entity| {
            let senses = senses(game, who);
            let knows = senses.lost().or(senses.heard());
            knows.map(|knows| knows.since)
        };
        game.step_ticks(30)?;
        assert!(since(&game, brief).is_some());
        game.step_ticks(90)?;
        assert_eq!([brief, late].map(|who| since(&game, who)), [None; 2]);
        let here = Transform3d::at(-8, 0, -4).facing(-Vec3::X);
        game.set(late, here)?;
        game.step_ticks(2)?;
        assert!(since(&game, late).is_some_and(|since| since > seconds(1.9)));
        assert_eq!(since(&game, late), since(&game, caller));
        game.step_ticks(65)?;
        let all = [caller, brief, late];
        assert_eq!(all.map(|who| since(&game, who)), [None; 3]);
    }
    Ok(())
}

/// One who is blinded has lost whom he saw, and forgets him like anybody else. His sight comes back.
#[test]
fn a_blinded_guard_sees_nobody() -> Result {
    let mut game = started(open);
    let guard = post(&mut game, Vec3::ZERO, vec3(0, 0, -6), stands());
    let thief = thief(&mut game, vec3(0, 0, -6), Vec3::ZERO);
    game.step_ticks(5)?;
    let sees = senses(&game, guard);
    assert!(sees.sees().is_some());
    let cone = Angle::degrees(110);
    game.set(guard, sees.sight(0, cone))?;
    game.step_ticks(2)?;
    let blind = senses(&game, guard);
    assert_eq!(blind.sees(), None);
    assert_eq!(blind.lost().and_then(|lost| lost.who), Some(thief));
    game.step_ticks(190)?;
    let blind = senses(&game, guard);
    assert_eq!((blind.sees(), blind.lost()), (None, None));
    game.set(guard, blind.sight(18, cone))?;
    game.step_ticks(7)?;
    assert!(senses(&game, guard).sees().is_some());
    Ok(())
}

/// What somebody carries hides neither him nor anybody from him, and does not hold him up. It hides
/// others, from where it is in the world.
#[test]
fn what_is_carried_goes_with_its_bearer() -> Result {
    let mut game = started(yard);
    let guard = post(
        &mut game,
        vec3(-3, 0, -6),
        vec3(4, 0, -6),
        Orders::default(),
    );
    let thief = thief(&mut game, vec3(4, 0, -6), Vec3::ZERO);
    let camera = Transform3d::at(-6, 1, -6).facing(Vec3::X);
    let camera = game.spawn((camera, Senses3d::of(PEOPLE).sight(15, Angle::degrees(60))))?;
    let board = Collider3d::cuboid(1.5, 1.9, 0.1).standing().on(CRATES);
    game.run(move |mut entities: Entities<'_>| {
        // Before the guard, and on the guard's side of the thief, who looks north.
        let across = Transform3d::at(-0.6, 0, 0).facing(Vec3::X);
        for (bearer, held) in [(guard, Transform3d::at(0, 0, -0.6)), (thief, across)] {
            let board = entities.spawn((held, board));
            entities.attach(board).to(bearer).keep_local(held);
        }
    })?;
    game.step_ticks(8)?;
    let seen = senses(&game, guard)
        .sees()
        .expect("his own board hides nobody");
    assert_eq!(seen.who, Some(thief));
    assert_eq!(senses(&game, camera).sees(), None, "it hides others");
    game.step_until(seconds(3), |game| Ok(at(game, guard).x > 2))
}

/// A camera on a wall has senses and no legs.
#[test]
fn a_camera_sees_without_walking() -> Result {
    let mut game = started(yard);
    let up = vec3(-6, 3, -6);
    let down = Transform3d::from(up).facing(vec3(4, -3, 0));
    let camera = game.spawn((down, Senses3d::of(PEOPLE).sight(15, Angle::degrees(60))))?;
    let thief = thief(&mut game, vec3(4, 0, -6), Vec3::ZERO);
    game.step_ticks(2)?;
    assert_eq!(
        senses(&game, camera).sees().and_then(|seen| seen.who),
        Some(thief)
    );
    Ok(())
}

/// A chase, a loss, a search and a round are part of the world: a rewind and a code reload go on just as
/// the game did.
#[test]
fn what_a_guard_has_in_mind_is_part_of_the_world() -> Result {
    let mut game = started(yard);
    post(&mut game, vec3(-6, 0, 0), vec3(4, 0, 6), Orders::default());
    thief(&mut game, vec3(3, 0, 6), vec3(0, 0, -4));
    game.step_ticks(80)?;
    let handoff = game.__take_reload_handoff()?;
    let mut seen = Vec::new();
    for _ in 0..90 {
        game.step()?;
        seen.push(game.digest());
    }
    game.rewind(90)?;
    let (mut after, kept, refusal, ..) = new_game(yard).__start_for_reload(&handoff)?;
    assert!(kept, "{refusal:?}");
    for digest in seen {
        game.step()?;
        after.step()?;
        assert_eq!([game.digest(), after.digest()], [digest; 2]);
    }
    Ok(())
}

/// An order that names a mark nobody set, and senses in a scene that never uses them, are refused.
#[test]
fn what_cannot_work_is_said() {
    let mut game = started(open);
    post(&mut game, Vec3::ZERO, vec3(1, 0, 0), Orders::default());
    let error = game.step().expect_err("no mark is set");
    assert_eq!(error.code(), "T0630");
    let said = error.to_string();
    assert!(said.contains("\"post\""), "{said}");
    // Only a build for the tools keeps who gave an order.
    assert_eq!(
        said.contains("senses3d.rs:"),
        cfg!(feature = "dev"),
        "{said}"
    );

    let mut game = Game::new("Unstepped")
        .component::<Senses3d>()
        .scene(|_: &mut Scene| {})
        .test()
        .expect("a game");
    let camera = (Transform3d::ORIGIN, Senses3d::of(PEOPLE));
    let error = game.spawn(camera).expect_err("no step");
    assert_eq!(error.code(), "T0627");
}

/// A tool attached to the game, which asks as `thrum mcp` and the tools page do.
#[cfg(feature = "dev")]
struct Tool(std::io::BufReader<std::net::TcpStream>);

#[cfg(feature = "dev")]
impl Tool {
    fn attach(game: &mut TestGame) -> Result<Self> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        game.__dev_connect(listener.local_addr().expect("its address"))?;
        let (tool, _) = listener.accept().expect("the game connects");
        tool.set_read_timeout(Some(std::time::Duration::from_millis(5)))
            .expect("a read timeout");
        Ok(Self(std::io::BufReader::new(tool)))
    }

    fn ask(&mut self, game: &mut TestGame, request: &serde_json::Value) -> serde_json::Value {
        use std::io::{BufRead as _, Write as _};
        writeln!(self.0.get_mut(), "{request}").expect("the request is sent");
        let mut line = String::new();
        for _ in 0..400 {
            assert!(game.__dev_pump());
            if self.0.read_line(&mut line).is_ok_and(|read| read > 0) {
                return serde_json::from_str(&line).expect("a reply");
            }
        }
        panic!("no reply to {request}");
    }

    fn minds(&mut self, game: &mut TestGame) -> serde_json::Value {
        let ask = serde_json::json!({"id": 1, "request": "minds"});
        self.ask(game, &ask)["result"].take()
    }
}

/// The tools tell a guard's order, the line that gave it, whom he knows and why he does not see him.
#[cfg(feature = "dev")]
#[test]
fn the_tools_say_what_he_has_in_mind() -> Result {
    let mut game = started(yard);
    post(
        &mut game,
        vec3(-4, 0, 0),
        vec3(-4, 0, -6),
        Orders::default(),
    );
    let thief = thief(&mut game, vec3(-4, 0, -6), Vec3::ZERO);
    let mut tool = Tool::attach(&mut game)?;
    game.step_ticks(12)?;
    let told = tool.minds(&mut game);
    assert_eq!(told["of"], 1, "{told}");
    let guard = &told["minds"][0];
    let says = |guard: &serde_json::Value, key: &str, part: &str| {
        let said = guard[key].to_string();
        assert!(said.contains(part), "{key} says {said}");
    };
    says(guard, "name", "guard");
    says(guard, "order", "run_to thief at (-4, 0, -6)");
    says(guard, "order", "senses3d.rs:");
    says(guard, "knows", "thief, seen for");

    // Round the wall he goes, and out of sight.
    game.set(thief, Transform3d::at(6, 0, 0))?;
    game.step_for(seconds(0.9))?;
    let told = tool.minds(&mut game);
    let guard = &told["minds"][0];
    says(guard, "order", "running search (");
    says(guard, "knows", "after getting there");
    says(guard, "looks", "thief");
    says(guard, "looks", "is hidden");
    says(guard, "before", "run_to thief at");
    says(guard, "before", "until it lost thief and");

    let one = serde_json::json!({"id": 2, "request": "minds", "entity": guard["entity"]});
    assert_eq!(tool.ask(&mut game, &one)["result"]["of"], 1);
    let thief = format!("{:032x}", 0xdead);
    let nobody = serde_json::json!({"id": 3, "request": "minds", "entity": thief});
    let refused = tool.ask(&mut game, &nobody);
    assert!(refused.get("error").is_some(), "{refused}");
    Ok(())
}

/// What is wrong with a guard who looks for nobody is said.
#[cfg(feature = "dev")]
#[test]
fn the_tools_say_that_nobody_can_be_seen() -> Result {
    let mut game = started(yard);
    let senses = Senses3d::of(HEDGE);
    posted(&mut game, vec3(-4, 0, 0), Vec3::ZERO, stands(), &senses);
    thief(&mut game, vec3(-4, 0, -6), Vec3::ZERO);
    let mut tool = Tool::attach(&mut game)?;
    game.step_ticks(12)?;
    let looks = tool.minds(&mut game)["minds"][0]["looks"].to_string();
    assert!(
        looks.contains("nothing in the scene has a collider"),
        "{looks}"
    );
    Ok(())
}
