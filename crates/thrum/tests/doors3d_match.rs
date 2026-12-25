//! One door in a match: whoever opens it, everybody has it open, and nobody is shut in by it.

use thrum::{RulesModule, prelude::*};

const GROUND: Layer = Layer::new("ground");

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD)]
    go: Stick,
    #[bind(Key::E)]
    hand: Button,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
mod rules {
    use super::{GROUND, Walk};
    use thrum::prelude::*;

    /// A wall across the way with one door in it, and a guard who goes to and fro through that.
    pub(super) fn build(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
        for x in [-4.5, 4.5] {
            level.add_box(vec3(x, 1.5, 0), vec3(8, 3, 0.2), GROUND);
        }
        let leaf = Collider3d::cuboid(1, 2.1, 0.05).standing().on(GROUND);
        entities.spawn((Transform3d::ORIGIN, leaf, Door3d::swings()));
        let body = Collider3d::capsule(0.3, 1.8).standing();
        entities.spawn((
            Transform3d::at(1, 0, -3),
            body,
            Walker3d::new().shuts_doors(),
        ));
    }

    pub(super) fn walker(joined: Joined) -> impl Spawn {
        (
            Transform3d::at(joined.player.index(), 0, 3).facing(vec3(0, 0, -1)),
            Collider3d::capsule(0.3, 1.8).standing(),
        )
    }

    pub(super) fn walk(
        me: Entity,
        at: &mut Transform3d,
        shape: &Collider3d,
        walk: &Walk,
        space: Space3d<'_>,
        tick: Tick,
    ) {
        let step = vec3(walk.go.x, 0, -walk.go.y) * (tick.dt() * 2);
        let moved = space.move_shape(at.position, shape, step);
        at.follow(&moved.except(me).on(GROUND));
    }

    pub(super) fn hand(
        people: Query<'_, (&Player, &Transform3d)>,
        input: Inputs<'_, Walk>,
        mut doors: Doors3d<'_>,
    ) {
        for (player, at) in &people {
            let eyes = at.position + Vec3::UP * num(1.6);
            if input.of(*player).hand.pressed
                && let Some((_, door)) = doors.ahead(eyes, vec3(0, 0, -1), 1.6)
            {
                door.open(at.position);
            }
        }
    }

    pub(super) fn patrol(mut guards: Query<'_, (&mut Walker3d, &Transform3d)>) {
        for (guard, at) in &mut guards {
            if guard.stood() > seconds(1) {
                guard.walk_to(vec3(1, 0, if at.position.z > 0 { -3 } else { 3 }));
            }
        }
    }
}

fn house() -> Game {
    Game::new("Door match")
        .add(RulesModule::declared(
            module_path!(),
            "crate::doors3d_match::rules",
            Some("the rules of the door"),
            None,
            (None, None, "it", None),
        ))
        .multiplayer(Multiplayer::players(1..=2))
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(rules::build);
            scene
                .players()
                .spawn(rules::walker)
                .control(rules::walk)
                .unpredicted();
            scene.rules((rules::hand, rules::patrol));
            scene.rules((doors3d::step, walkers3d::step));
        })
}

#[test]
fn a_guest_opens_a_door_and_walks_through_it() -> Result {
    let mut table = TestMatch::new(house)?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.5))?;
    let me = table.peer(guest).my_player()?;
    // From where he stands to the door, which he opens, and on through it while the guard comes and goes.
    let mut north = Num::from(3);
    for tick in 0..420 {
        let who = table.peer(guest).character(me)?;
        let at = table.peer(guest).get::<Transform3d>(who)?.position;
        let to = if at.z > 0.9 {
            vec3(0, 0, 0.8)
        } else {
            vec3(0, 0, -2)
        };
        let way = to - at;
        let way = vec2(way.x, -way.z).clamp_length(1);
        table.peer(guest).steer(Walk::GO, way);
        if tick % 60 == 59 {
            table.peer(guest).press(Walk::HAND);
        }
        table.step_for(seconds(1.0 / 60.0))?;
        assert!(table.digests_agree(), "tick {tick}");
        north = north.min(at.z);
    }
    assert!(north < -1.5, "{north:?}");
    Ok(())
}
