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

fn game() -> Game {
    Game::new("Hop")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            scene.players().spawn(ball).control(roll);
        })
}

#[test]
fn the_late_join_baseline_carries_the_confirmed_hops_height_and_turn() -> Result {
    let mut table = TestMatch::new(game)?;
    let ball = table.host().my_character()?;
    let grounded = table.host().get::<Transform3d>(ball)?;
    table.host().steer(Drive::GO, vec2(1, 0));
    table.host().steer(Drive::BEARING, Angle::degrees(90));
    table.host().press(Drive::HOP);
    table.step_for(seconds(0.05))?;
    let peer = table.join(Link::default())?;
    table.step_for(seconds(0.2))?;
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
