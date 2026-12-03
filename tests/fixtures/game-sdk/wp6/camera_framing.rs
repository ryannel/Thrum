use thrum::prelude::*;
fn main() -> Result {
    game().run()
}
pub fn game() -> Game {
    Game::new("Camera framing")
        .add(rules_module!(crate::rules))
        .scene(|s: &mut Scene| {
            s.background(Color::rgb(0.7, 0.28, 0.10));
            s.camera(Camera2d::exactly(16.0, 9.0));
            s.on_enter(rules::actor);
            s.each_frame(show);
        })
}
#[derive(LocalActions)]
struct Local {
    #[bind(Key::E)]
    ease: Button,
}
fn show(keys: MyInput<Local>, mut active: Screen<bool>, mut camera: Screen<Camera2d>) {
    if keys.ease.pressed {
        *active = true;
    }
    if *active {
        camera.ease_to(Camera2d::fit_height(9.0), seconds(1));
    }
}
mod rules {
    use thrum::prelude::*;
    pub fn actor(mut entities: Entities) {
        entities.spawn((
            Transform2d::at(-7, 0),
            Shape2d::circle(0.8).color(Color::rgb(0.0, 1.0, 0.0)),
        ));
    }
}
