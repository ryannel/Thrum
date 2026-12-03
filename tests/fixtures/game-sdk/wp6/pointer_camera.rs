use thrum::prelude::*;

fn main() -> Result {
    game().run()
}

pub fn game() -> Game {
    Game::new("Pointer and camera")
        .add(rules_module!(crate::rules))
        .scene(|scene: &mut Scene| {
            scene.on_enter(rules::actor);
            scene.camera(Camera2d::fit_height(10.0));
            scene.each_frame(show);
        })
}

#[derive(LocalActions)]
struct Local {
    #[bind(Key::E)]
    zoom: Button,
}

fn show(
    mut ui: Ui<'_>,
    pointer: Pointer,
    keys: MyInput<'_, Local>,
    mut zoom: Screen<'_, bool>,
    mut camera: Screen<'_, Camera2d>,
) {
    if keys.zoom.pressed {
        *zoom = true;
    }
    if *zoom {
        camera.ease_to(Camera2d::fit_height(5.0), seconds(1));
    }
    ui.top_left(|ui| ui.text(format!("Pointer {:?}", pointer.position())));
}

mod rules {
    use thrum::prelude::*;

    pub fn actor(mut entities: Entities) {
        entities.spawn((
            Transform2d::ORIGIN,
            Shape2d::circle(1.0).color(Color::rgb(0.0, 1.0, 0.0)),
        ));
    }
}
