use marble::rules::*;
use thrum::prelude::*;
use thrum::TestGame;

/// Plays the ball toward places on the course, as a player with a pad would.
struct Pilot {
    game: TestGame,
    ball: Entity,
    /// Eight ways at full push, changed eight times a second, as a hand on the keys does.
    keys: bool,
}

impl Pilot {
    fn new() -> Result<Self> {
        let mut game = marble::game().test()?;
        game.step()?;
        let ball = game.character(Player::FIRST)?;
        Ok(Self { game, ball, keys: false })
    }

    fn at(&self) -> Result<Vec3> {
        Ok(self.game.get::<Transform3d>(self.ball)?.position)
    }

    /// Roll toward a place until the ball is within a metre of it.
    fn to(&mut self, x: f32, z: f32, speed: i32) -> Result<bool> {
        for tick in 0..1500 {
            if self.keys && tick % 8 != 0 {
                self.game.step()?;
                continue;
            }
            let velocity = self.game.get::<Body3d>(self.ball)?.velocity();
            let heading = Angle::degrees(self.game.get::<Ball>(self.ball)?.heading);
            let away = vec3(x, 0, z) - self.at()?;
            let away = vec3(away.x, 0, away.z);
            if away.length() < 1 {
                return Ok(true);
            }
            let push = (away.normalized_or_zero() * speed - velocity) * num(0.45);
            let push = Rot3::about_y(Angle::ZERO - heading).rotate(vec3(push.x, 0, push.z));
            let push = vec2(push.x, -push.z);
            let key = |along: Num| if along.abs() < num(0.4) { Num::ZERO } else { along.sign() };
            let push = if self.keys { vec2(key(push.x), key(push.y)) } else { push };
            self.game.steer(Roll::PUSH, Stick::toward(push));
            self.game.step()?;
        }
        Ok(false)
    }

    fn wait(&mut self, wait: Seconds) -> Result {
        self.game.steer(Roll::PUSH, Stick::ZERO);
        self.game.step_for(wait)
    }

    fn run(&self) -> Result<Run> {
        self.game.resource::<Run>()
    }
}

#[test]
fn the_course_can_be_finished_and_the_best_time_is_kept() -> Result {
    finish(Pilot::new()?)
}

#[test]
fn the_course_can_be_finished_with_keys() -> Result {
    finish(Pilot { keys: true, ..Pilot::new()? })
}

fn finish(mut pilot: Pilot) -> Result {
    for (x, z, speed) in [(0.0, -20.0, 12), (0.0, -36.0, 10), (0.0, -43.0, 4)] {
        assert!(pilot.to(x, z, speed)?);
    }
    pilot.wait(seconds(1))?;
    assert_eq!(pilot.run()?.reached, 1);
    let crates = pilot.game.find::<With<Crate>>();
    assert!(crates.len() < 12 || crates.iter().any(|it| pilot.game.get::<Transform3d>(*it).unwrap().position.z < -36));

    for (x, z, speed) in [(-12.0, -44.0, 5), (-25.0, -44.0, 4), (-26.0, -46.5, 2)] {
        assert!(pilot.to(x, z, speed)?);
    }
    assert_eq!(pilot.run()?.reached, 2);

    let deck = pilot.game.single::<With<Deck>>()?;
    pilot.wait(seconds(0.1))?;
    // Wait for it to come in, so that a whole rest is left to board in.
    pilot.game.step_until(seconds(10), |game| Ok(game.get::<Transform3d>(deck)?.position.z < -55))?;
    pilot.game.step_until(seconds(10), |game| Ok(game.get::<Transform3d>(deck)?.position.z > num(-51.51)))?;
    assert!(pilot.to(-26.0, -51.0, 3)?);
    pilot.wait(seconds(0.2))?;
    pilot.game.step_until(seconds(10), |game| Ok(game.get::<Transform3d>(deck)?.position.z < num(-61.49)))?;
    assert!(pilot.to(-26.0, -66.0, 4)?, "the ball rode the deck");
    assert_eq!(pilot.run()?.reached, 3);

    let gate = pilot.game.single::<With<Gate>>()?;
    assert_eq!(pilot.game.get::<Gate>(gate)?.open, 0);
    assert!(pilot.to(-29.0, -66.6, 3)?);
    assert!(pilot.to(-29.0, -72.4, 4)?);
    assert!(pilot.to(-29.0, -67.0, 4)?);
    assert_eq!(pilot.game.get::<Gate>(gate)?.open, 1, "the weight holds the plate down");

    for (x, z, speed) in [
        (-23.0, -68.0, 5), (-23.0, -81.0, 7), (-23.0, -88.5, 8), (-21.3, -94.5, 8), (-23.0, -100.0, 8), (-21.3, -104.5, 9),
        (-23.0, -116.0, 9),
    ] {
        assert!(pilot.to(x, z, speed)?);
    }
    let run = pilot.run()?;
    assert!(run.done && run.record && run.falls == 0);
    let kept = pilot.game.slot::<Best>(BEST);
    assert!(matches!(kept, Loaded::Ready(best) if best.ticks == run.ticks), "the best time is in its slot");
    println!("finished in {} ticks", run.ticks);

    pilot.wait(seconds(2))?;
    pilot.game.screen().advance(seconds(0.02))?;
    pilot.game.screen().advance(seconds(0.02))?;
    assert!(pilot.game.screen().has_text("A new best time"));
    pilot.game.screen().click("Roll again")?;
    pilot.game.step_ticks(2)?;
    let again = pilot.run()?;
    assert!(!again.started && again.reached == 0);
    assert_eq!(pilot.game.count::<With<Crate>>(), 12);
    assert_eq!(pilot.game.resource::<Best>()?.ticks, run.ticks);
    Ok(())
}

#[test]
fn a_fall_returns_to_the_last_checkpoint() -> Result {
    let mut pilot = Pilot::new()?;
    pilot.game.set_resource(Run { reached: 1, started: true, ..Run::default() })?;
    pilot.game.set(pilot.ball, Transform3d::at(-10, -4, -40))?;
    pilot.game.step_until(seconds(4), |game| Ok(game.resource::<Run>()?.falls == 1))?;
    pilot.game.step_for(seconds(1))?;
    assert!(pilot.at()?.distance(STARTS[1]) < 1);
    Ok(())
}

#[test]
fn the_plate_wants_something_heavy() -> Result {
    let mut pilot = Pilot::new()?;
    let plate = pilot.game.single::<With<Plate>>()?;
    let crates = pilot.game.find::<With<Crate>>();
    pilot.game.set(crates[0], Transform3d::at(-29, num(-4.4), num(-74.4)))?;
    pilot.game.step_for(seconds(1))?;
    assert!(!pilot.game.get::<Plate>(plate)?.pressed, "a crate is too light");
    pilot.game.set(pilot.ball, Transform3d::at(-29, -3, num(-73.4)))?;
    pilot.game.step_for(seconds(1))?;
    assert!(pilot.game.get::<Plate>(plate)?.pressed, "the ball is heavy enough while it stays");
    Ok(())
}

#[test]
fn the_pad_and_the_keys_both_roll_the_ball() -> Result {
    let mut pilot = Pilot::new()?;
    pilot.game.screen().pad_connected(true);
    pilot.game.screen().pad_stick(Pad::LEFT_STICK, 0.0, 1.0);
    for _ in 0..30 {
        pilot.game.screen().advance(seconds(1.0 / 60.0))?;
        pilot.game.step()?;
    }
    let pad = pilot.at()?.z;
    assert!(pad < 0, "the stick rolls it ahead, to {pad:?}");

    let mut pilot = Pilot::new()?;
    pilot.game.screen().key(Key::W, true);
    for _ in 0..30 {
        pilot.game.screen().advance(seconds(1.0 / 60.0))?;
        pilot.game.step()?;
    }
    assert_eq!(pilot.at()?.z, pad);
    Ok(())
}

#[test]
fn the_ball_is_heard() -> Result {
    let mut pilot = Pilot::new()?;
    let mut heard = Vec::new();
    let mut loudest: f32 = 0.0;
    pilot.game.steer(Roll::PUSH, Stick::UP);
    for _ in 0..300 {
        pilot.game.step()?;
        let mut screen = pilot.game.screen();
        screen.advance(seconds(1.0 / 60.0))?;
        heard.extend(screen.sounds().into_iter().map(|played| format!("{:?}", played.sound)));
        loudest = screen.sounding().iter().map(|loop_| loop_.volume).fold(loudest, f32::max);
    }
    assert!(loudest > 0.5, "the roll swells to {loudest}");
    for name in ["crate", "bump", "checkpoint"] {
        assert!(heard.iter().any(|sound| sound.contains(name)), "{name} in {heard:?}");
    }
    Ok(())
}

#[test]
fn escape_and_start_both_open_the_pause_menu() -> Result {
    let mut pilot = Pilot::new()?;
    let mut screen = pilot.game.screen();
    screen.key(Key::Escape, true);
    screen.advance(seconds(0.02))?;
    screen.key(Key::Escape, false);
    screen.advance(seconds(0.02))?;
    assert!(screen.has_text("Paused"));
    screen.click("Resume")?;
    screen.advance(seconds(0.02))?;
    assert!(!screen.has_text("Paused"));
    screen.pad_connected(true);
    screen.pad(Pad::START);
    screen.advance(seconds(0.02))?;
    screen.advance(seconds(0.02))?;
    assert!(screen.has_text("Start over"));
    Ok(())
}
