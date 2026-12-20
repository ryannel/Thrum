//! Checks that a prefab whose rigid body cannot be made is refused at startup by name.

use thrum::prelude::*;

prefabs! {
    const LOOSE: Prefab = "loose";
    const SHIFTED: Prefab = "shifted";
    const NONAGON: Prefab = "nonagon";
    const DENTED: Prefab = "dented";
    const BODILESS: Prefab = "bodiless";
    const BALL: Prefab = "ball";
}

fn drop_ball(mut entities: Entities<'_>) {
    entities.spawn(BALL.at(0, 10));
}

/// Run one second of a scene that spawns the ball prefab, and print its velocity and place.
#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn fall(game: Game) {
    let mut game = game.test().expect("the game starts");
    for _ in 0..60 {
        game.step().expect("a tick");
    }
    let ball = game.single::<With<Body2d>>().expect("one ball");
    let body = game.get::<Body2d>(ball).expect("a body");
    let at = game.get::<Transform2d>(ball).expect("a place");
    println!(
        "velocity {:?} {:?} place {:?} {:?}",
        body.velocity().x,
        body.velocity().y,
        at.position.x,
        at.position.y
    );
}

fn sound() -> (Body2d, Collider2d) {
    (Body2d::dynamic(), Collider2d::circle(0.5))
}

#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    let ring: Vec<Vec2> = (0..9)
        .map(|k| Angle::turns(Num::from(k) / Num::from(9)).direction())
        .collect();
    let dent = [vec2(-1, 0), vec2(0, 0.2), vec2(1, 0), vec2(0, 1)];
    let mut game = Game::new("body prefabs")
        .tick_rate(60)
        .prefab(BALL, (Body2d::dynamic(), Collider2d::circle(0.5)));
    game = match case.as_str() {
        "no-collider" => game.prefab(LOOSE, (Body2d::dynamic(),)),
        _ => game.prefab(LOOSE, sound()),
    };
    game = match case.as_str() {
        "offset" => game.prefab(
            SHIFTED,
            (Body2d::dynamic(), Collider2d::circle(0.5).offset(0, 1)),
        ),
        _ => game.prefab(SHIFTED, sound()),
    };
    game = match case.as_str() {
        "nine" => game.prefab(NONAGON, (Body2d::dynamic(), Collider2d::polygon(&ring))),
        _ => game.prefab(NONAGON, sound()),
    };
    game = match case.as_str() {
        "concave" => game.prefab(DENTED, (Body2d::dynamic(), Collider2d::polygon(&dent))),
        _ => game.prefab(DENTED, sound()),
    };
    game = match case.as_str() {
        "polygon-alone" => game.prefab(BODILESS, (Collider2d::polygon(&dent[..3]),)),
        _ => game.prefab(BODILESS, sound()),
    };
    match case.as_str() {
        "fall-default" => {
            return fall(game.scene(|scene: &mut Scene| {
                scene.on_enter(drop_ball);
                scene.rules(physics::step);
            }));
        }
        "fall-scene" => {
            return fall(game.scene(|scene: &mut Scene| {
                scene.physics2d(Physics2d::gravity(vec2(1, -2)));
                scene.on_enter(drop_ball);
                scene.rules(physics::step);
            }));
        }
        "no-step" => return fall(game.scene(|scene: &mut Scene| scene.on_enter(drop_ball))),
        _ => {}
    }
    let game = game.scene(|scene: &mut Scene| scene.rules(physics::step));
    match game.test() {
        Ok(_) if case == "sound" => println!("started"),
        Ok(_) => panic!("{case}: must refuse at startup"),
        Err(error) => println!("{error}"),
    }
}
