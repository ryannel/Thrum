//! A one-file game on the public Game SDK.

use rules::{drop_rocks, fall, ship, steer};
use thrum::prelude::*;

fn main() -> Result {
    game().run()
}

/// Describe the ship, falling hazards and their rules.
pub fn game() -> Game {
    Game::new("Rockfall")
        .add(rules_module!(crate::rules))
        .scene(play)
}

fn play(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.players().spawn(ship).control(steer);
    scene.rules((drop_rocks.every(seconds(0.4)), fall));
}

mod rules {
    use thrum::prelude::*;

    #[derive(Actions)]
    pub(crate) struct Pilot {
        #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
        pub steer: Axis,
    }

    #[derive(Component)]
    pub(crate) struct Rock(pub(crate) Num);

    pub(crate) fn ship() -> impl Spawn {
        (
            Transform2d::at(0, -7),
            Shape2d::triangle(1.4).color(Color::rgb(0.25, 0.9, 0.83)),
        )
    }

    pub(crate) fn steer(at: &mut Transform2d, pilot: &Pilot, tick: Tick) {
        at.position.x =
            (at.position.x + pilot.steer * Num::from(9) * tick.dt()).clamp(num(-11.25), num(11.25));
    }

    pub(crate) fn drop_rocks(mut entities: Entities<'_>, mut random: Random) {
        let x = random.between(num(-11.0), num(11.0));
        let speed = random.between(num(4.0), num(8.0));
        entities.spawn((
            Rock(speed),
            Transform2d::at(x, 8.0),
            Shape2d::circle(0.75).color(Color::rgb(0.86, 0.37, 0.26)),
        ));
    }

    pub(crate) fn fall(
        mut rocks: Query<'_, (Entity, &Rock, &mut Transform2d)>,
        mut entities: Entities<'_>,
        tick: Tick,
    ) {
        for (rock, speed, at) in &mut rocks {
            at.position.y -= speed.0 * tick.dt();
            if at.position.y < -10 {
                entities.despawn(rock);
            }
        }
    }
}
