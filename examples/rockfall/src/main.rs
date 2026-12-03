//! A one-file game on the public Game SDK.

use rules::{GameOver, Play, Score, crash, drop_rocks, fall, ship, steer};
use thrum::prelude::*;

fn main() -> Result {
    game().run()
}

/// Describe the ship, falling hazards and their rules.
pub fn game() -> Game {
    Game::new("Rockfall")
        .add(rules_module!(crate::rules))
        .scene(play)
        .scene(game_over)
}

fn play(scene: &mut Scene<Play>) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.players().spawn(ship).control(steer);
    scene.resource(Score::default());
    scene.rules((drop_rocks.every(seconds(0.4)), fall, crash));
    scene.each_frame(score);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn score(mut ui: Ui<'_>, score: Res<'_, Score>) {
    ui.top_left(|ui| ui.text(format!("Dodged {}", score.0)));
}

fn game_over(scene: &mut Scene<GameOver>) {
    scene.background(Color::NIGHT);
    scene.accepts::<Play>();
    scene.each_frame(result);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn result(mut ui: Ui<'_>, over: Res<'_, GameOver>, mut request: Request<'_>) {
    ui.modal("Game over", |ui| {
        ui.text(format!("You dodged {} rocks", over.dodged));
        if ui.button("Play again").clicked() {
            request.scene(Play);
        }
    });
}

mod rules {
    use thrum::prelude::*;

    const ROCKS: Layer = Layer::new("rockfall rocks");

    #[derive(Scene, Default)]
    pub(crate) struct Play;

    #[derive(Scene)]
    pub(crate) struct GameOver {
        pub(crate) dodged: u32,
    }

    #[derive(Resource, Default)]
    pub(crate) struct Score(pub(crate) u32);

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
            Collider2d::circle(0.52),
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
            Collider2d::circle(0.75).on(ROCKS),
        ));
    }

    pub(crate) fn fall(
        mut rocks: Query<'_, (Entity, &Rock, &mut Transform2d)>,
        mut entities: Entities<'_>,
        tick: Tick,
        mut score: ResMut<'_, Score>,
    ) {
        for (rock, speed, at) in &mut rocks {
            at.position.y -= speed.0 * tick.dt();
            if at.position.y < -10 && entities.despawn(rock) {
                score.0 += 1;
            }
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK supplies these frame and rule parameters by value"
    )]
    pub(crate) fn crash(
        ships: Query<'_, Entity, With<Player>>,
        space: Space2d<'_>,
        score: Res<'_, Score>,
        mut scenes: Scenes<'_>,
    ) {
        for ship in &ships {
            if space.touching(ship).on(ROCKS).any() {
                scenes.go_to(GameOver { dodged: score.0 });
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_score_travels_to_the_result_and_play_again_starts_at_zero() -> Result {
        let mut game = game().test()?;
        // Sail away from the first falling cluster, then wait near the middle.
        game.screen().key(Key::D, true);
        game.step_ticks(60)?;
        game.screen().key(Key::D, false);
        game.step_ticks(130)?;
        game.screen().key(Key::A, true);
        game.step_ticks(58)?;
        game.screen().key(Key::A, false);
        game.step_until(seconds(18), |game| Ok(game.in_scene::<GameOver>()))?;
        assert!(game.scene::<GameOver>()?.dodged > 0);
        game.screen().picture(true)?;
        game.screen().key(Key::Enter, true);
        game.screen().key(Key::Enter, false);
        game.screen().picture(true)?;
        game.step()?;
        assert!(game.in_scene::<Play>());
        assert_eq!(game.resource::<Score>()?.0, 0);
        Ok(())
    }
}
