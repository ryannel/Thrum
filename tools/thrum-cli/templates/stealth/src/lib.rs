// A walled court at night: carry a bell out of the house past two guards who look and listen.
//
// `rules.rs` is the world and everything that changes it. `screen.rs` is what a player sees and
// hears. The tests at the end of this file play the night.

mod art;
mod rules;
mod screen;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Night")
        .add(rules_module!(crate::rules))
        // Bright enough to see where one goes, and dark enough to hide.
        .look(Look::standard().exposure(0.8))
        .scene((rules::court, screen::court))
        .add(rules::prefabs)
}

#[cfg(test)]
mod tests {
    use thrum::TestGame;

    use super::{
        game,
        rules::{GATE, Guard, Night, Sneak, Thief},
    };
    use thrum::prelude::*;

    /// Walk through these places, as a player would.
    fn go(game: &mut TestGame, places: &[(f32, f32)]) -> Result {
        let thief = game.character(Player::FIRST)?;
        for &(x, z) in places {
            for _ in 0..900 {
                let at = game.get::<Transform3d>(thief)?.position;
                let way = vec3(num(x) - at.x, 0, num(z) - at.z);
                if way.length() < num(0.3) {
                    break;
                }
                // Looking north, a push up walks north.
                let push = way.normalized_or_zero();
                game.steer(Sneak::LOOK, (Angle::ZERO, Angle::ZERO));
                game.steer(Sneak::GO, vec2(push.x, -push.z));
                game.step()?;
            }
        }
        game.steer(Sneak::GO, Stick::ZERO);
        game.step()
    }

    /// Open the door that the thief has walked up to.
    fn open(game: &mut TestGame) -> Result {
        let thief = game.character(Player::FIRST)?;
        let door = game.get::<Thief>(thief)?.reaches.expect("a door");
        game.press(Sneak::HAND);
        game.step_until(seconds(2), |game| Ok(game.get::<Door3d>(door)?.is_open()))
    }

    fn guards(game: &mut TestGame) -> Result<Vec<Entity>> {
        game.run(|guards: Query<Entity, With<Guard>>| guards.iter().collect::<Vec<_>>())
    }

    /// A night without guards, for the way in and out.
    fn alone() -> Result<TestGame> {
        let mut game = game().test()?;
        game.step()?;
        for guard in guards(&mut game)? {
            game.despawn(guard)?;
        }
        Ok(game)
    }

    #[test]
    fn the_bell_can_be_carried_out() -> Result {
        let mut game = alone()?;
        let gate = (GATE.x.f32(), GATE.z.f32() + 4.0);
        // Past the well and between the hedges to the west door, and through the rooms.
        let to_the_door = [
            (-10.5, 10.0),
            (-6.5, 6.0),
            (-5.5, 0.0),
            (0.0, -1.0),
            (1.0, -8.4),
        ];
        let to_the_bell = [
            (4.5, -8.4),
            (6.0, -5.0),
            (10.4, -4.8),
            (10.4, -8.0),
            (12.6, -10.2),
        ];
        go(&mut game, &to_the_door)?;
        go(&mut game, &[(1.6, -8.4)])?;
        open(&mut game)?;
        go(&mut game, &to_the_bell)?;
        assert!(game.resource::<Night>()?.carried.is_some());
        // Out by the south door.
        go(
            &mut game,
            &[(10.4, -8.0), (10.4, -4.8), (5.8, -5.6), (5.8, -4.3)],
        )?;
        open(&mut game)?;
        go(&mut game, &[(5.8, 0.0)])?;
        go(&mut game, &[(-5.5, 0.0), (-6.5, 6.0), (-10.5, 10.0), gate])?;
        assert!(game.resource::<Night>()?.away.is_some());
        game.screen().advance(seconds(0.02))?;
        assert!(game.screen().has_text("Away with the bell"));
        Ok(())
    }

    /// Behind a shut door a thief is not seen, and a guard who hears him comes through it.
    #[test]
    fn a_shut_door_hides_the_thief_until_he_is_heard() -> Result {
        let mut game = game().test()?;
        game.step()?;
        let thief = game.character(Player::FIRST)?;
        let [guard, other] = guards(&mut game)?[..] else {
            panic!("two guards");
        };
        game.despawn(other)?;
        let before = Transform3d::at(5.8, 0, 0).facing(vec3(0, 0, -1));
        game.set(guard, before)?;
        let behind = vec3(6, 0, -5.5);
        game.set(thief, Transform3d::from(behind))?;
        game.step_for(seconds(1))?;
        assert!(game.get::<Senses3d>(guard)?.sees().is_none());
        game.run(move |mut noises: ResMut<Noises3d>| noises.make(behind, 30))?;
        let caught = |game: &TestGame| Ok(game.resource::<Night>()?.caught.is_some());
        game.step_until(seconds(12), caught)
    }

    #[test]
    fn a_pebble_brings_a_guard() -> Result {
        let mut game = game().test()?;
        game.step()?;
        let guards = guards(&mut game)?;
        let pebble = vec3(-8, 0, 0);
        game.run(move |mut noises: ResMut<Noises3d>| noises.make(pebble, 14))?;
        game.step_until(seconds(14), |game| {
            let near = |guard: &Entity| {
                let at = game.get::<Transform3d>(*guard).map(|at| at.position);
                at.is_ok_and(|at| at.distance(pebble) < 2)
            };
            Ok(guards.iter().any(near))
        })
    }

    #[test]
    fn who_is_seen_is_caught_and_the_night_begins_again() -> Result {
        let mut game = game().test()?;
        game.step()?;
        let thief = game.character(Player::FIRST)?;
        let guard = guards(&mut game)?[0];
        let at = game.get::<Transform3d>(guard)?.position;
        let before = vec3(0, 0, 5);
        game.set(guard, Transform3d::from(at).facing(before))?;
        game.set(thief, Transform3d::from(at + before))?;
        let caught = |game: &TestGame| Ok(game.resource::<Night>()?.caught.is_some());
        game.step_until(seconds(6), caught)?;
        game.step_until(seconds(4), move |game| Ok(!caught(game)?))?;
        let thief = game.character(Player::FIRST)?;
        assert!(game.get::<Transform3d>(thief)?.position.z > GATE.z);
        Ok(())
    }
}
