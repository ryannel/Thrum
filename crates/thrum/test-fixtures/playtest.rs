//! The worker `thrum playtest` builds for a game, for a small game whose settings break it.

extern crate thrum_engine as thrum;

use std::io::Write as _;

use thrum::{Playtest, prelude::*};

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
mod rules {
    use thrum::prelude::*;

    #[derive(Actions)]
    pub(super) struct Legs {
        #[bind(Keys::A_D)]
        pub(super) walk: Axis,
    }

    /// The ground, each of whose faults waits at the seventh tick.
    #[expect(
        clippy::struct_excessive_bools,
        reason = "each toggle plants one fault"
    )]
    #[derive(Settings)]
    pub(super) struct Ground {
        #[slider(0.5..=2.0, default = 1.0)]
        pub(super) grip: Num,
        #[toggle]
        pub(super) pit: bool,
        #[toggle]
        pub(super) bog: bool,
        #[toggle]
        pub(super) wall: bool,
        /// The scenario's own check breaks on this tick, after the world has finished it.
        #[toggle]
        pub(super) blind: bool,
    }

    #[derive(Component, Default)]
    pub(super) struct Walker {
        pub(super) stumbling: bool,
    }

    #[derive(Event)]
    pub(super) struct Stepped;

    #[derive(Event)]
    pub(super) struct Home;

    #[derive(Scene, Default)]
    pub(super) struct Path {
        pub(super) from: Num,
    }

    pub(super) fn path(scene: &mut Scene<Path>) {
        scene.players().spawn(walker).control(walk);
        scene.rules(faults);
    }

    fn walker(path: Res<'_, Path>) -> impl Spawn + use<> {
        (Walker::default(), Transform2d::at(path.from, 0))
    }

    fn walk(
        walker: &mut Walker,
        at: &mut Transform2d,
        legs: &Legs,
        ground: Res<'_, Ground>,
        mut random: Random,
        mut stepped: Emit<'_, Stepped>,
        mut home: Emit<'_, Home>,
    ) {
        walker.stumbling = random.chance(num(0.1));
        if !walker.stumbling {
            at.position.x += legs.walk * ground.grip * num(0.1);
            stepped.send(Stepped);
            if at.position.x >= 10 {
                home.send(Home);
            }
        }
    }

    fn faults(ground: Res<'_, Ground>, tick: Tick) -> Result {
        if tick.number() != Tick::test(7).number() {
            return Ok(());
        }
        assert!(!ground.pit, "fell into the pit");
        if ground.wall {
            return Err(Error::invalid("path", "a wall is in the way"));
        }
        #[expect(
            clippy::infinite_loop,
            reason = "a rule that hangs is what the runner must stop"
        )]
        if ground.bog {
            loop {
                std::hint::spin_loop();
            }
        }
        Ok(())
    }
}

use rules::{Ground, Home, Legs, Path, Stepped, Walker};

/// Walk to the end of the path, at a pace the bot changes now and then.
fn walk_home(test: &mut Playtest) {
    test.lasts(seconds(4));
    let mut pace = Num::ONE;
    test.bot(move |game, random| {
        if random.chance(num(0.1)) {
            pace = random.between(num(0.5), num(1.0));
        }
        game.steer(Legs::WALK, pace);
        Ok(())
    });
    measure(test);
}

/// Walk on with the hands of a recording kept in the folder the game runs in.
fn walk_again(test: &mut Playtest) {
    test.recording("hands.thrum-rec");
    measure(test);
}

/// A bot that moves the walker itself, which no recording could repeat.
fn cheat(test: &mut Playtest) {
    test.scene(Path { from: num(3.0) });
    test.bot(|game, _| {
        let walker = game.character(Player::FIRST)?;
        game.set(walker, Transform2d::at(9, 0))
    });
}

fn measure(test: &mut Playtest) {
    let at = |game: &thrum::TestGame| -> Result<Num> {
        let walker = game.character(Player::FIRST)?;
        Ok(game.get::<Transform2d>(walker)?.position.x)
    };
    test.goal("home", move |game| Ok(at(game)? >= 10));
    test.count::<Home>("homecomings");
    test.times("at home", move |game| Ok(at(game)? >= 10));
    test.ends_when(|game| {
        let blind = game.resource::<Ground>()?.blind;
        assert!(
            !blind || game.committed_tick() < 7,
            "lost sight of the path"
        );
        Ok(false)
    });
    test.number("reached", at).more_is_better();
    test.count::<Stepped>("steps");
    test.times("stumbles", |game| {
        Ok(game
            .get::<Walker>(game.character(Player::FIRST)?)?
            .stumbling)
    })
    .less_is_better();
    test.number("nothing", |_| Ok(None::<u32>));
}

fn game() -> Game {
    Game::new("Footpath")
        // The macro reads a game's own source folder, which this file is not in.
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::rules",
            Some("footpath"),
            None,
            (None, None, "it", None),
        ))
        .settings::<Ground>()
        .scene(rules::path)
        .playtest(walk_home)
        .playtest(walk_again)
        .playtest(cheat)
}

fn main() -> std::process::ExitCode {
    // What a game prints is never taken for the worker's own words.
    let mut out = std::io::stdout();
    if out.write_all(b"a line the game leaves open").is_err() {
        return std::process::ExitCode::FAILURE;
    }
    game().__playtest_worker(game)
}
