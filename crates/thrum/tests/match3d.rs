//! A match in 3D: predicted characters, a wall the rules raise, and a late joiner who is told of
//! both, with no window.

use thrum::{RulesModule, prelude::*};

const GROUND: Layer = Layer::new("ground");
const TICK: f64 = 1.0 / 60.0;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

#[derive(Component)]
struct Hero {
    fall: Num,
}

#[derive(Resource, Default)]
struct Works(u32);

mod rules {
    use super::{GROUND, Hero, Walk, Works};
    use thrum::prelude::*;

    /// A hill, and a wall across the way that goes up a second in.
    pub(super) fn build(mut level: LevelMut3d<'_>) {
        let hill = [[0, 0, 0, 0], [0, 1, 1, 0], [0, 1, 1, 0], [0, 0, 0, 0]];
        level.load(&Terrain::from_heights(hill, 4), GROUND);
    }

    pub(super) fn raise(mut level: LevelMut3d<'_>, mut works: ResMut<'_, Works>) {
        works.0 += 1;
        if works.0 == 60 {
            level.add_box(vec3(4, 1, 0), vec3(0.5, 4, 12), GROUND);
        }
    }

    pub(super) fn hero(joined: Joined) -> impl Spawn {
        (
            Transform3d::at(-5, 1, joined.player.index()),
            Collider3d::capsule(0.35, 1.8).standing(),
            Hero { fall: Num::ZERO },
        )
    }

    pub(super) fn walk(
        at: &mut Transform3d,
        hero: &mut Hero,
        shape: &Collider3d,
        walk: &Walk,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        hero.fall -= tick.dt() * 20;
        let velocity = vec3(walk.x * 5, hero.fall, 0);
        let moved = level
            .move_shape(at.position, shape, velocity * tick.dt())
            .on(GROUND);
        hero.fall = moved.slide(velocity).y;
        at.follow(&moved);
    }
}

fn game() -> Game {
    Game::new("Hill match")
        .add(RulesModule::declared(
            module_path!(),
            "crate::match3d::rules",
            Some("hill rules"),
            None,
            (None, None, "it", None),
        ))
        .resource(Works::default())
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            scene.on_enter(rules::build);
            scene.rules(rules::raise);
            scene.players().spawn(rules::hero).control(rules::walk);
        })
}

#[test]
fn a_predicted_walk_over_a_hill_agrees_and_a_late_joiner_meets_the_raised_wall() -> Result {
    let mut table = TestMatch::new(game)?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.5))?;
    let hero = table.peer(guest).my_character()?;
    table.peer(guest).steer(Walk::X, 1);
    let mut top = Num::ZERO;
    for _ in 0..150 {
        table.step_for(seconds(TICK))?;
        assert!(table.digests_agree());
        top = top.max(table.host().get::<Transform3d>(hero)?.position.y);
    }
    // Over the hill, and stopped by the wall that went up on the way.
    let at = table.host().get::<Transform3d>(hero)?.position;
    assert!(top > num(0.99), "{top:?}");
    assert!((at.x - 3.39).abs() < 0.02, "{at:?}");

    let late = table.join(Link::delayed(seconds(0.06)))?;
    let mut seated = 0;
    for _ in 0..60 {
        table.step_for(seconds(TICK))?;
        if seated > 0 || table.peer(late).my_player().is_ok() {
            seated += 1;
            assert!(table.digests_agree());
        }
    }
    assert!(seated > 20);
    assert_eq!(table.peer(late).level3d().piece_count(), 2);
    Ok(())
}
