//! The game `thrum new my-game --template first-person` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("first-person/src/lib.rs");

/// The guard whom the book has its reader type into this game, in the words of the book.
#[cfg(test)]
mod guarded {
    use thrum::TestGame;

    include!("guard.rs");

    use crate::{
        rules::{self, Walk},
        screen,
    };

    /// The cloister with the guard in it, as the chapter says to put him there.
    fn cloister(scene: &mut Scene) {
        scene.on_enter(post_a_guard);
        scene.rules((guard, walkers3d::step));
    }

    fn game() -> Result<(TestGame, Entity)> {
        let mut game = Game::new("Cloister")
            .scene((rules::cloister, cloister, screen::cloister))
            .add(rules::prefabs)
            .test()?;
        game.step()?;
        let player = game.character(Player::FIRST)?;
        let body = Collider3d::capsule(0.35, 1.8).standing();
        game.set(player, body.on(PEOPLE))?;
        let guard = game.single::<With<Guard>>()?;
        Ok((game, guard))
    }

    fn place(game: &TestGame, who: Entity) -> Result<Vec3> {
        Ok(game.get::<Transform3d>(who)?.position)
    }

    #[test]
    fn a_noise_brings_the_guard() -> Result {
        let (mut game, guard) = game()?;
        let bell = vec3(-10, 0, -4);
        game.run(move |mut noises: ResMut<Noises3d>| noises.make(bell, 30))?;
        game.step_until(seconds(12), |game| {
            Ok(place(game, guard)?.distance(bell) < 2)
        })
    }

    /// He can't get up to it. He stands under it for a while and goes back.
    #[test]
    fn a_bell_on_the_gate_tower_does_not_keep_the_guard() -> Result {
        let (mut game, guard) = game()?;
        let bell = vec3(0, 8.5, -13);
        game.run(move |mut noises: ResMut<Noises3d>| noises.make(bell, 60))?;
        let below = vec3(0, 0, -11);
        game.step_until(seconds(15), |game| {
            Ok(place(game, guard)?.distance(below) < 2)
        })?;
        let posts: Vec<Vec3> = game.run(|level: Level3d| level.marks(POST).collect::<Vec<_>>())?;
        game.step_until(seconds(30), move |game| {
            let at = place(game, guard)?;
            let round = game.get::<Senses3d>(guard)?.heard().is_none();
            Ok(round && posts.iter().any(|post| post.distance(at) < num(0.5)))
        })
    }

    /// He sees the player before him, runs after him, loses him behind the gallery's columns, looks
    /// for him there and is upon him.
    #[test]
    fn the_guard_chases_who_runs_from_him() -> Result {
        let (mut game, guard) = game()?;
        let player = game.character(Player::FIRST)?;
        game.set(player, Transform3d::at(1, 0, -3))?;
        game.step_until(seconds(6), |game| {
            Ok(game.get::<Senses3d>(guard)?.sees().is_some())
        })?;
        // Between two columns, and down the gallery behind them.
        game.steer(Walk::GO, Stick::LEFT);
        game.step_for(seconds(2.2))?;
        game.steer(Walk::GO, Stick::DOWN);
        game.step_for(seconds(1.5))?;
        game.steer(Walk::GO, Stick::ZERO);
        assert!(place(&game, player)?.x < -8, "in the gallery");
        game.step_until(seconds(8), |game| {
            Ok(place(game, guard)?.distance(place(game, player)?) < num(1.5))
        })
    }
}
