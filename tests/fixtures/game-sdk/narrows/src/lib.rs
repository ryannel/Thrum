mod art;
mod rules;
use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Narrows")
        .tick_rate(20)
        .add(rules_module!(crate::rules))
        .content::<rules::Channel>("channels")
        .resource(rules::Helm::default())
        .scene(port)
}

fn port(scene: &mut Scene) {
    scene.background(Color::rgb(0.012, 0.045, 0.088));
    scene.camera(Camera2d::exactly(32.0, 18.0));
    scene.tiles(Tileset::new(art::SHIP).solid('#', Layer::new("breakwater")));
    scene.on_enter(rules::harbour);
    scene.shader(art::PILOT);
    scene.players().spawn(rules::launch).control(rules::pilot);
    scene.each_frame(instruments);
}

fn instruments(mut ui: Ui<'_>, helm: Res<'_, rules::Helm>) {
    ui.top_left(|ui| {
        ui.title("NARROWS");
        ui.text(format!("Berth 07   {:+} cm", helm.offset));
    });
    ui.top_right(|ui| {
        ui.text(format!("Drift {:+} cm/s", helm.drift * 20));
        ui.bar((helm.drift.abs() as f32) / 30.0);
    });
    ui.bottom_center(|ui| {
        ui.text(match helm.phase {
            0 => "Space   /   Cast off",
            1 => "A   Port   /   D   Stbd",
            2 => "SECURE   /   Space",
            _ => "MISSED   /   Space",
        });
    });
}
