use thrum::prelude::*;
fn main() -> Result {
    game().run()
}
pub fn game() -> Game {
    Game::new("Title")
        .tick_rate(10)
        .add(rules_module!(crate::rules))
        .scene(|s: &mut Scene<rules::Title>| {
            s.accepts::<rules::Play>();
            s.each_frame(show);
        })
        .scene(|s: &mut Scene<rules::Play>| {
            s.each_frame(playing);
        })
}
fn show(mut ui: Ui, mut request: Request) {
    ui.modal("Title", |ui| {
        if ui.button("Play").clicked() {
            request.scene(rules::Play(17));
        }
    });
}
fn playing(mut ui: Ui, room: Res<rules::Play>) {
    ui.text(format!("Room {}", room.0));
}
mod rules {
    use thrum::prelude::*;
    #[derive(Scene, Default)]
    pub struct Title;
    #[derive(Scene)]
    pub struct Play(pub u32);
}
