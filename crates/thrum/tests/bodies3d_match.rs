//! A match of 3D bodies: crates that players push, one world on every machine, and a guest who
//! joins in the middle of a pile.

use thrum::{RulesModule, TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");
const TICK: f64 = 1.0 / 60.0;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

mod rules {
    use super::{GROUND, Walk};
    use thrum::prelude::*;

    pub(super) fn yard(mut entities: Entities<'_>) {
        for (x, y) in [(2, 0), (2, 1), (4, 0), (9, 0), (9, 1), (9, 2)] {
            entities.spawn((
                Transform3d::at(x, Num::from(y) + num(0.5), 0),
                Body3d::dynamic(),
                Collider3d::cuboid(1, 1, 1),
            ));
        }
    }

    /// A ball every 12 ticks until twelve have fallen.
    pub(super) fn pour(mut entities: Entities<'_>, tick: Tick) {
        if tick.every(seconds(0.2)) && tick.number() < Tick::test(144).number() {
            entities.spawn((
                Transform3d::at(-6, 4, 0),
                Body3d::dynamic().bounce(0.2).spinning(vec3(0, 0, 1)),
                Collider3d::sphere(0.4),
            ));
        }
    }

    pub(super) fn walker(joined: Joined) -> impl Spawn {
        (
            Transform3d::at(-1, 0, joined.player.index()),
            Body3d::kinematic(),
            Collider3d::capsule(0.4, 1.8).standing(),
        )
    }

    /// A kinematic character moves with the level's move and takes no Body3d.
    pub(super) fn walk(
        at: &mut Transform3d,
        shape: &Collider3d,
        walk: &Walk,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        let step = vec3(*walk.x * 4 * tick.dt(), 0, 0);
        at.follow(&level.move_shape(at.position, shape, step).on(GROUND));
    }

    /// A dynamic character steers through its body.
    pub(super) fn drive(body: &mut Body3d, walk: &Walk) {
        let fall = body.velocity().y;
        body.set_velocity(vec3(*walk.x * 4, fall, 0));
    }
}

fn game(control: impl Fn(&mut Scene) + Send + Sync + 'static) -> Game {
    Game::new("Crate match")
        .add(RulesModule::declared(
            module_path!(),
            "crate::bodies3d_match::rules",
            Some("crate rules"),
            None,
            (None, None, "it", None),
        ))
        .multiplayer(Multiplayer::players(1..=4))
        .scene(move |scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(rules::yard);
            scene.rules((rules::pour, physics3d::step));
            control(scene);
        })
}

fn walkers() -> Game {
    game(|scene| {
        scene.players().spawn(rules::walker).control(rules::walk);
    })
}

fn drivers() -> Game {
    game(|scene| {
        scene.players().spawn(rules::walker).control(rules::drive);
    })
}

fn crates(game: &mut TestGame) -> Result<Vec<Vec3>> {
    game.run(|crates: Query<'_, (&Transform3d, &Body3d)>| {
        let dynamic = crates.iter().filter(|(_, body)| body.is_dynamic());
        dynamic.map(|(at, _)| at.position).collect()
    })
}

#[test]
fn players_push_crates_in_one_world_and_a_late_guest_joins_a_falling_pile() -> Result {
    let mut table = TestMatch::new(walkers)?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.4))?;
    let before = crates(table.host())?;
    table.peer(guest).steer(Walk::X, 1);
    for _ in 0..100 {
        table.step_for(seconds(TICK))?;
        assert!(table.digests_agree());
    }
    let after = crates(table.host())?;
    assert!(
        before.iter().zip(&after).any(|(a, b)| b.x > a.x + 1),
        "{before:?} {after:?}"
    );

    let late = table.join(Link::delayed(seconds(0.06)))?;
    let mut seated = 0;
    for _ in 0..90 {
        table.step_for(seconds(TICK))?;
        if seated > 0 || table.peer(late).my_player().is_ok() {
            seated += 1;
            assert!(table.digests_agree());
        }
    }
    assert!(seated > 40);
    assert_eq!(crates(table.peer(late))?.len(), crates(table.host())?.len());
    Ok(())
}

/// A character driven through its body is played ahead with the rest of a small world.
#[test]
fn a_character_steered_through_its_body_answers_its_player_ahead_of_the_host() -> Result {
    let mut table = TestMatch::new(drivers)?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(1))?;
    let hero = table.peer(guest).my_character()?;
    let start = table.host().get::<Transform3d>(hero)?.position.x;
    table.peer(guest).steer(Walk::X, 1);
    // The host has yet to hear of the key.
    table.step_for(seconds(0.05))?;
    assert_eq!(table.host().get::<Transform3d>(hero)?.position.x, start);
    table.peer(guest).screen().picture(true)?;
    let shown = table.peer(guest).shown::<Pose3d>(hero)?.position[0];
    assert!(shown > -0.95, "{start:?} {shown}");
    table.step_for(seconds(1))?;
    assert!(table.digests_agree());
    Ok(())
}
