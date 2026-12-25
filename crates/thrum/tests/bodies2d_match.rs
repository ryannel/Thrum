//! SIM-2D WP13.2: a game of bodies that are poured, pushed by each player's character and
//! struck holds one world across a match of two peers on the SDK's test harness, with no
//! window, at 60 ticks a second.

use thrum::prelude::*;
use thrum::{NewGame, RulesModule, TestGame};

const STONE: Layer = Layer::new("stone");
const TICK: f64 = 1.0 / 60.0;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

#[derive(Component)]
struct Crate;

#[derive(Component)]
struct Hero;

/// How many balls have been poured, and how many pairs touch now.
#[derive(Resource, Default)]
struct Yard {
    poured: u32,
    touching: i32,
}

mod rules {
    use super::{Crate, Hero, ReplacedFloor, STONE, Walk, Yard};
    use thrum::prelude::*;

    pub(super) fn build_replaceable_floor(
        mut level: LevelMut2d<'_>,
        mut floor: ResMut<'_, ReplacedFloor>,
        mut entities: Entities<'_>,
    ) {
        floor.piece = Some(level.add_rect(Rect::new(vec2(-30, -1), vec2(30, 0)), STONE));
        entities.spawn((
            Transform2d::at(0, 0.5),
            Body2d::dynamic(),
            Collider2d::rect(1, 1),
            Crate,
        ));
        entities.spawn((
            Transform2d::at(0, 1.5),
            Body2d::dynamic(),
            Collider2d::rect(1, 1),
            Crate,
        ));
    }

    pub(super) fn replace_floor_at_tick_30(
        mut level: LevelMut2d<'_>,
        mut floor: ResMut<'_, ReplacedFloor>,
        tick: Tick,
    ) {
        if !floor.done && tick.number() >= Tick::test(30).number() {
            if let Some(old) = floor.piece.take() {
                level.remove(old);
            }
            floor.piece = Some(level.add_rect(Rect::new(vec2(-30, -1), vec2(30, 0)), STONE));
            floor.done = true;
        }
    }

    pub(super) fn yard(mut level: LevelMut2d<'_>, mut entities: Entities<'_>) {
        level.add_rect(Rect::new(vec2(-30, -1), vec2(30, 0)), STONE);
        level.add_rect(Rect::new(vec2(-31, -1), vec2(-30, 10)), STONE);
        level.add_rect(Rect::new(vec2(30, -1), vec2(31, 10)), STONE);
        for (index, x) in (0_i32..).zip([4, 6]) {
            entities.spawn((
                Transform2d::at(x, 0.5),
                Body2d::dynamic().density(1 + index),
                Collider2d::rect(1, 1),
                Crate,
            ));
        }
        for level in 0..3 {
            entities.spawn((
                Transform2d::at(-8, Num::from(level) + num(0.5)),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
            ));
        }
    }

    /// A ball every 12 ticks until 16 have fallen, then one strike into the pile.
    pub(super) fn pour(mut entities: Entities<'_>, mut yard: ResMut<'_, Yard>, tick: Tick) {
        if yard.poured < 16 && tick.every(seconds(0.2)) {
            let lane = Num::from(i32::try_from(yard.poured % 5).unwrap_or(0));
            entities.spawn((
                Transform2d::at(num(-14.0) + lane * num(0.7), 6),
                Body2d::dynamic().bounce(0.2),
                Collider2d::circle(0.3),
            ));
            yard.poured += 1;
        }
        if tick.number() == Tick::test(420).number() {
            entities.spawn((
                Transform2d::at(-14, 1),
                Body2d::dynamic().density(4).moving(vec2(14, 1)),
                Collider2d::circle(0.4),
            ));
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rules take their parameters by value"
    )]
    pub(super) fn count(contacts: Events<'_, Contact2d>, mut yard: ResMut<'_, Yard>) {
        for contact in contacts.read() {
            match contact.kind {
                ContactKind::Began => yard.touching += 1,
                ContactKind::Ended => yard.touching -= 1,
                ContactKind::Pressed => {}
            }
        }
    }

    pub(super) fn walker(joined: Joined) -> impl Spawn {
        (
            Transform2d::at(num(-2.0) + Num::from(joined.player.index()), 0.8),
            Body2d::kinematic(),
            Collider2d::rect(0.8, 1.6),
            Hero,
        )
    }

    /// A kinematic character moves with the level's move and takes no Body2d.
    pub(super) fn walk(at: &mut Transform2d, walk: &Walk, level: Level2d<'_>, tick: Tick) {
        let step = vec2(*walk.x * 4 * tick.dt(), 0);
        let next = level
            .move_shape(at.position, &Collider2d::rect(0.8, 1.6), step)
            .on(STONE);
        at.follow(&next);
    }

    pub(super) fn rider(joined: Joined) -> impl Spawn {
        (
            Transform2d::at(num(-2.0) + Num::from(joined.player.index()), 0.8),
            Body2d::dynamic().mass(70).upright(),
            Collider2d::capsule(0.4, 1.6),
            Hero,
        )
    }

    /// A dynamic character steers through its body.
    pub(super) fn drive(body: &mut Body2d, walk: &Walk) {
        let fall = body.velocity().y;
        body.set_velocity(vec2(*walk.x * 4, fall));
    }
}

fn base(name: &'static str, multiplayer: bool) -> NewGame {
    let game = Game::new(name)
        .add(RulesModule::declared(
            module_path!(),
            "crate::bodies2d_match::rules",
            Some(name),
            None,
            (None, None, "it", None),
        ))
        .tick_rate(60)
        .resource(Yard::default())
        .component::<Crate>()
        .component::<Hero>();
    if multiplayer {
        game.multiplayer(Multiplayer::players(1..=4))
    } else {
        game
    }
}

fn walkers() -> Game {
    base("bodies-walkers", true).scene(|scene: &mut Scene| {
        scene.on_enter(rules::yard);
        scene.rules((rules::pour, physics::step, rules::count));
        scene.players().spawn(rules::walker).control(rules::walk);
    })
}

fn riders(multiplayer: bool, unpredicted: bool) -> Game {
    base("bodies-riders", multiplayer).scene(move |scene: &mut Scene| {
        scene.on_enter(rules::yard);
        scene.rules((rules::pour, physics::step, rules::count));
        let line = scene.players().spawn(rules::rider).control(rules::drive);
        if unpredicted {
            let _ = line.unpredicted();
        }
    })
}

fn riders_predicted() -> Game {
    riders(true, false)
}

fn riders_unpredicted() -> Game {
    riders(true, true)
}

/// Step one authority tick and require the guest's world to agree with the host's.
fn agree(table: &mut TestMatch, ticks: u32) -> Result {
    for _ in 0..ticks {
        table.step_for(seconds(TICK))?;
        assert!(
            table.digests_agree(),
            "digests differ at host tick {}",
            table.host().committed_tick()
        );
    }
    Ok(())
}

/// Whether a shown pose is the confirmed transform's place.
fn at_place(shown: Pose2d, at: Transform2d) -> bool {
    (vec2(num(shown.position[0]), num(shown.position[1])) - at.position).length() < num(0.0001)
}

fn crate_x(game: &mut TestGame) -> Result<Vec<Num>> {
    game.run(|crates: Query<'_, &Transform2d, With<Crate>>| {
        crates.iter().map(|at| at.position.x).collect::<Vec<_>>()
    })
}

fn asleep(game: &mut TestGame) -> Result<usize> {
    game.run(|bodies: Query<'_, &Body2d>| bodies.iter().filter(|body| body.asleep()).count())
}

// (1)(3) Each player's kinematic character walks into a crate on both machines; the guest's
// own screen shows its character ahead of the confirmed place, every dynamic body at its
// confirmed place, and the two worlds agree at every tick.
#[test]
fn bodies2d_match_kinematic_characters_push_crates_in_one_world() -> Result {
    let mut table = TestMatch::new(walkers)?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(1))?;
    let before = crate_x(table.host())?;
    let hero = table.peer(guest).my_character()?;
    table.peer(guest).steer(Walk::X, 1);
    let host_hero = table.host().my_character()?;
    table.host().steer(Walk::X, 1);
    let mut ahead = 0;
    for _ in 0..150 {
        agree(&mut table, 1)?;
        let confirmed = table.host().get::<Transform2d>(hero)?.position;
        let game = table.peer(guest);
        game.screen().picture(true)?;
        let shown: Pose2d = game.shown(hero)?;
        if num(shown.position[0]) > confirmed.x + num(0.001) {
            ahead += 1;
        }
    }
    assert!(
        ahead > 100,
        "the guest's own character was ahead in {ahead} of 150 pictures"
    );
    table.peer(guest).steer(Walk::X, 0);
    table.host().steer(Walk::X, 0);
    agree(&mut table, 120)?;
    let after = crate_x(table.host())?;
    assert!(
        before.iter().zip(&after).any(|(a, b)| b > &(*a + 1)),
        "a character pushed a crate: {before:?} then {after:?}"
    );
    // Once the crates rest, the guest's confirmed crates are the host's, bit for bit.
    assert_eq!(
        crate_x(table.peer(guest))?,
        after,
        "the guest's crates are the host's"
    );
    assert!(table.host().get::<Transform2d>(host_hero)?.position.x > num(-1.0));
    let game = table.peer(guest);
    game.screen().picture(true)?;
    let bodies = game.run(|bodies: Query<'_, (Entity, &Body2d), Without<Hero>>| {
        bodies
            .iter()
            .filter(|(_, body)| body.is_dynamic())
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    })?;
    assert!(bodies.len() >= 5);
    for body in bodies {
        let shown: Pose2d = game.shown(body)?;
        let at = game.get::<Transform2d>(body)?;
        assert!(
            at_place(shown, at),
            "a dynamic body is shown at its confirmed place"
        );
    }
    Ok(())
}

// (2) A guest that joins while the pile settles, with pairs touching and some bodies asleep,
// holds the host's digest from its first tick on.
#[test]
fn bodies2d_match_a_late_joiner_holds_a_settling_pile() -> Result {
    let mut table = TestMatch::new(walkers)?;
    table.step_for(seconds(2.5))?;
    let touching = table.host().resource::<Yard>()?.touching;
    let sleeping = asleep(table.host())?;
    assert!(touching > 0, "pairs touch when the guest joins");
    assert!(sleeping > 0, "some bodies sleep when the guest joins");
    assert!(
        table.host().resource::<Yard>()?.poured < 16,
        "the pour goes on"
    );
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    let mut first = None;
    for _ in 0..300 {
        table.step_for(seconds(TICK))?;
        // The harness keeps a guest's digests from the tick it is seated in the match.
        if first.is_none() && table.peer(guest).my_player().is_ok() {
            first = Some(table.host().committed_tick());
        }
        if first.is_some() {
            assert!(
                table.digests_agree(),
                "digests differ at host tick {}",
                table.host().committed_tick()
            );
        }
    }
    let first = first.expect("the guest is seated");
    assert!(
        first < table.host().committed_tick() - 200,
        "seated within a second and a half"
    );
    println!(
        "guest joined with {touching} pairs touching and {sleeping} bodies asleep; seated at host tick {first}"
    );
    Ok(())
}

#[derive(Resource, Default)]
struct ReplacedFloor {
    piece: Option<LevelPiece>,
    done: bool,
}

fn replaceable_floor_game() -> Game {
    base("bodies-floor-replace", true).scene(|scene: &mut Scene| {
        scene.camera(Camera2d::exactly(24.0, 14.0));
        scene.resource(ReplacedFloor::default());
        scene.on_enter(rules::build_replaceable_floor);
        scene.rules((rules::replace_floor_at_tick_30, physics::step));
    })
}

// Review Must Fix 1: replacing a level piece with identical geometry advances piece.id in
// world state; a late-joining guest with an empty LevelCache must still match the host's
// sleep state and world digest from its very first seated tick.
#[test]
fn bodies2d_match_late_joiner_agrees_after_level_piece_replacement() -> Result {
    let mut table = TestMatch::new(replaceable_floor_game)?;
    for _ in 0..160 {
        table.step_for(seconds(TICK))?;
    }
    assert_eq!(asleep(table.host())?, 2, "both crates sleep on host");
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    let mut seated = false;
    for _ in 0..120 {
        table.step_for(seconds(TICK))?;
        if !seated && table.peer(guest).my_player().is_ok() {
            seated = true;
        }
        if seated {
            assert!(
                table.digests_agree(),
                "digests differ after level piece replacement at host tick {} (host asleep={}, guest asleep={})",
                table.host().committed_tick(),
                asleep(table.host())?,
                asleep(table.peer(guest))?,
            );
        }
    }
    assert!(seated, "guest seated in match");
    Ok(())
}

// (4) A dynamic character steered through its Body2d plays in a match and alone. In a world too dear to play
// ahead it is shown at its confirmed place while the worlds agree, with and without the mark that asks for that.
#[test]
fn bodies2d_match_a_dynamic_character_is_confirmed_state_in_a_crowd() -> Result {
    riders(false, false).test()?;
    for riders in [riders_predicted, riders_unpredicted] {
        confirmed_riders(riders)?;
    }
    Ok(())
}

fn confirmed_riders(riders: fn() -> Game) -> Result {
    let mut table = TestMatch::setup(riders)
        .tick_cost(seconds(0.005))
        .start_match()?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(1))?;
    let hero = table.peer(guest).my_character()?;
    let start = table.host().get::<Transform2d>(hero)?.position.x;
    table.peer(guest).steer(Walk::X, 1);
    for _ in 0..120 {
        agree(&mut table, 1)?;
        let game = table.peer(guest);
        game.screen().picture(true)?;
        let shown: Pose2d = game.shown(hero)?;
        let at = game.get::<Transform2d>(hero)?;
        assert!(
            at_place(shown, at),
            "the guest's character is shown where it is confirmed"
        );
    }
    assert!(table.host().get::<Transform2d>(hero)?.position.x > start + 1);
    Ok(())
}
