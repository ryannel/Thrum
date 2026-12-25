use crate::game::multiplayer::tests::fixture_game;
use crate::prelude::*;

#[derive(Actions)]
struct Drive {
    #[bind(Keys::WASD, Keys::ARROWS)]
    go: Stick,
    #[bind(Mouse::look_x())]
    bearing: Heading,
    #[bind(Key::Space)]
    hop: Button,
}

#[derive(Component, Default)]
struct Ball {
    rise: Num,
}

fn ball(joined: Joined) -> impl Spawn {
    (
        Transform3d::at(joined.player.index() * 2, 0.5, 4),
        Ball::default(),
    )
}

// Example B's online hop, with the stick turned by the player's heading.
fn roll(at: &mut Transform3d, ball: &mut Ball, drive: &Drive, tick: Tick) {
    if drive.hop.pressed && at.position.y <= 0.5 {
        ball.rise = num(6.0);
    }
    ball.rise -= num(18.0) * tick.dt();
    let go = drive.bearing.angle().rotate(drive.go.into());
    let velocity = vec3(go.x * 4.0, ball.rise, -go.y * 4.0);
    at.position += velocity * tick.dt();
    if at.position.y <= 0.5 {
        at.position.y = num(0.5);
        ball.rise = Num::ZERO;
    } else {
        at.face(velocity);
    }
}

#[derive(Command)]
struct Lift;

fn lift(
    mut commands: Commands<'_, Lift>,
    mut characters: Query<'_, (&mut Transform3d, &mut Ball)>,
) {
    for _ in commands.read() {
        for (at, ball) in &mut characters {
            if at.position.y > num(0.65) {
                at.position.y += num(0.35);
                ball.rise += num(2.0);
            }
        }
    }
}

fn game() -> Game {
    Game::new("Hop")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            scene.rules(lift);
            scene.players().spawn(ball).control(roll);
        })
}

#[test]
fn the_late_join_baseline_carries_the_confirmed_hops_height_and_turn() -> Result {
    let mut table = TestMatch::new(|| fixture_game(game()))?;
    let ball = table.host().my_character()?;
    let grounded = table.host().get::<Transform3d>(ball)?;
    table.host().steer(Drive::GO, vec2(1, 0));
    table.host().steer(Drive::BEARING, Angle::degrees(90));
    table.host().press(Drive::HOP);
    table.step_for(seconds(0.05))?;
    let peer = table.join(Link::default())?;
    // The guest plays a few ticks ahead of the host, and the hop still rises on both.
    table.step_for(seconds(0.12))?;
    let in_air = table.peer(peer).get::<Transform3d>(ball)?;
    assert!(in_air.position.y > grounded.position.y);
    assert!(in_air.position.z < grounded.position.z);
    assert!(in_air.rotation.forward().y > 0);
    assert!(table.digests_agree());
    println!("Late join read height and rotation together: {in_air:?}");

    table.host().steer(Drive::GO, Vec2::ZERO);
    table.step_for(seconds(1))?;
    let landed = table.host().get::<Transform3d>(ball)?;
    assert_eq!(landed.position.y, grounded.position.y);
    assert_eq!(landed, table.peer(peer).get::<Transform3d>(ball)?);
    assert!(table.digests_agree());
    println!(
        "Landed with equal Transform3d and digest {:016x}",
        table.peer(peer).digest()
    );
    Ok(())
}

#[test]
fn the_delayed_guests_hop_is_shown_before_confirmation_and_eases_correction() -> Result {
    use thrum_network::session::PredictionEvent;

    // In a world too dear to play ahead, the guest's own ball is run alone.
    let mut table = TestMatch::setup(|| fixture_game(game()))
        .tick_cost(seconds(0.005))
        .start_match()?;
    table.step_for(seconds(0.3))?;
    let peer = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.9))?;
    let hero = table.peer(peer).my_character()?;
    let takeoff = table.peer(peer).shown::<Pose3d>(hero)?;
    table.peer(peer).steer(Drive::GO, vec2(1, 0));
    table.peer(peer).steer(Drive::BEARING, Angle::degrees(90));
    table.peer(peer).press(Drive::HOP);
    table.pulse()?;
    let input_tick = table.peers[peer.0].authored.unwrap();
    let mut pictured = None;
    for _ in 0..10 {
        let game = table.peer(peer);
        let last = game.committed_tick();
        assert!(
            last < input_tick,
            "no predicted hop at tick {last} before input {input_tick}"
        );
        game.screen().picture(true)?;
        let shown = game.shown::<Pose3d>(hero)?;
        if shown.position[1] > takeoff.position[1] + 0.02 {
            assert!(shown.position[2] < takeoff.position[2]);
            assert!(shown.rotation.forward().y > takeoff.rotation.forward().y);
            pictured = Some((last, shown));
            break;
        }
        table.pulse()?;
    }
    let (last, shown) = pictured.expect("a shown hop ahead of confirmation");
    println!(
        "Takeoff {takeoff:?}, shown {shown:?}, confirmed tick {last} < hop input {input_tick}"
    );

    // The host admits an ordered gameplay command while the guest is in
    // midair. The hop rule is unmodified and the speculative branch has not
    // observed the resulting height and vertical velocity yet.
    while table.host().committed_tick() < input_tick + 6 {
        table.pulse()?;
    }
    assert_eq!(table.host().send(Lift), Delivery::Queued);
    let mut corrected = false;
    for _ in 0..35 {
        let prior = table.peer(peer).shown::<Pose3d>(hero)?;
        table.pulse()?;
        let corrected_midair = table.peers[peer.0].observations.iter().any(|event| {
            let PredictionEvent::Corrected(correction) = event else {
                return false;
            };
            let Some(before) = correction.before.columns.get::<Transform3d>() else {
                return false;
            };
            let Some(after) = correction.after.columns.get::<Transform3d>() else {
                return false;
            };
            before.position.y > num(0.5)
                && after.position.y > num(0.5)
                && before.rotation != after.rotation
                && before.position.y != after.position.y
        });
        if corrected_midair {
            let game = table.peer(peer);
            let beginning = game.shown::<Pose3d>(hero)?;
            assert_eq!(beginning.position, prior.position);
            assert_eq!(beginning.rotation, prior.rotation);
            game.screen().advance(seconds(0.0375))?;
            let midpoint = game.shown::<Pose3d>(hero)?;
            game.screen().advance(seconds(0.0375))?;
            let target = game.shown::<Pose3d>(hero)?;
            let expected = beginning.rotation.interpolate(target.rotation, 0.5);
            assert!(
                (midpoint.rotation.forward() - expected.forward()).length_squared() < num(0.0001)
            );
            assert!(
                (midpoint.position[1] - f32::midpoint(beginning.position[1], target.position[1]))
                    .abs()
                    < 0.0001
            );
            println!("Midair easing from {beginning:?} via {midpoint:?} to {target:?}");
            corrected = true;
            break;
        }
    }
    assert!(
        corrected,
        "the authority command must correct while the guest is in the air"
    );

    table.peer(peer).steer(Drive::GO, Vec2::ZERO);
    table.step_for(seconds(1.0))?;
    let authority = table.host().get::<Transform3d>(hero)?;
    let replica = table.peer(peer).get::<Transform3d>(hero)?;
    assert_eq!(authority, replica);
    assert!(table.digests_agree());
    println!(
        "Confirmed Transform3d {replica:?} and common digest {:016x}",
        table.peer(peer).digest()
    );
    Ok(())
}
