//! Many names over many things, which cost a layout once and a move each picture.

use super::reach::Shown;
use crate::{self as thrum};
use thrum::prelude::*;

const WALLS: Layer = Layer::new("walls");

#[derive(Component)]
struct Fly(u16);

fn drift(mut flies: Query<'_, &mut Transform3d, With<Fly>>, tick: Tick) {
    for at in &mut flies {
        at.position.x += tick.dt() * num(0.6);
    }
}

fn swarm(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
    level.add(Model::cuboid(4, 3, 0.4), vec3(0, 0, 3), WALLS);
    for at in 0..200_u16 {
        let [x, z] = [at % 20, at / 20].map(Num::from);
        entities.spawn((Transform3d::at(x - 10, 0, z - 5), Fly(at)));
    }
}

/// Two hundred that fly, with a wall before some of them.
fn crowded(names: fn(&mut Scene)) -> Shown {
    let game = Game::new("Swarm").scene(move |scene: &mut Scene| {
        scene.camera(Camera3d::looking_at([0.0, 6.0, 16.0], [0.0; 3]));
        scene.on_enter(swarm);
        scene.rules(drift);
        names(scene);
    });
    Shown::of(game, [1920, 1080], 1.0)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame functions take their parameters by value"
)]
fn names(mut ui: Ui<'_>, flies: Query<'_, (Entity, &Fly)>) {
    for (fly, name) in &flies {
        ui.over(fly, |ui| {
            ui.text(format!("Fly {}", name.0));
            ui.bar(f32::from(name.0) / 200.0);
        })
        .hidden_by_walls();
    }
}

#[test]
fn two_hundred_names_are_laid_out_once_and_moved_after() {
    let mut shown = crowded(|scene| {
        scene.each_frame(names);
    });
    let first = shown.display.labels.laid;
    assert!((150..=200).contains(&first), "{first} were laid out");
    let mut seen = Vec::new();
    for _ in 0..30 {
        shown.game.step().expect("a tick");
        shown.pictures(1);
        seen.push(shown.display.labels.stands().next().expect("a name").0);
    }
    seen.dedup();
    assert!(seen.len() > 5, "they go with what they name: {seen:?}");
    let laid = shown.display.labels.laid;
    assert!(laid <= 200, "{laid} were laid out for two hundred names");
}

/// Every row of the picture is known by the line of the game that asked for it, whichever labels
/// have come and gone since its own was laid out.
#[cfg(feature = "dev")]
#[test]
fn a_row_is_known_by_what_asked_for_it() {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn some(mut ui: Ui<'_>, flies: Query<'_, (Entity, &Fly)>, time: Frame) {
        for (fly, name) in flies.iter().take(3) {
            if name.0 > 0 || time.tick.number().0 > 0 {
                ui.over(fly, |ui| ui.text(format!("Fly {}", name.0)));
            }
        }
        ui.top_left(|ui| ui.row(|ui| ui.slot(SpriteAsset::new("items/lantern")).count(2)));
    }
    let mut shown = crowded(|scene| {
        scene.each_frame(some);
    });
    for ticks in 0..2 {
        if ticks > 0 {
            shown.game.step().expect("a tick");
            shown.pictures(2);
        }
        let interface = shown.game.screen.interface.borrow();
        let known = shown.display.painted(&interface.submitted);
        let rows: usize = known.iter().map(|(rows, _)| rows).sum();
        let list = shown.display.painted.as_ref().expect("a list");
        assert_eq!(rows, list.rows.len());
        let mut names: Vec<_> = known
            .iter()
            .filter(|(_, one)| one.what == "text")
            .filter_map(|(_, one)| one.text.as_deref())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names, &["Fly 0", "Fly 1", "Fly 2"][1 - ticks..]);
        let slot = known.iter().find(|(_, one)| one.what == "control");
        let (_, slot) = slot.expect("a slot");
        assert_eq!(slot.text.as_deref(), Some("Lantern"));
    }
}
