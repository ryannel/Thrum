//! Many names over many things, which cost a layout once and a move each picture.

use thrum_ui::{Contact, Event};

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

#[derive(Component)]
struct Npc(u8);

#[derive(Clone, Copy, Default)]
struct Asked([u32; 3], u32);

/// Three who stand side by side, with labels over them.
fn street(labels: fn(&mut Scene)) -> Shown {
    let game = Game::new("Street").scene(move |scene: &mut Scene| {
        scene.camera(Camera3d::looking_at([0.0, 1.0, 9.0], [0.0; 3]));
        scene.on_enter(|mut entities: Entities<'_>| {
            for at in 0..3_u8 {
                entities.spawn((Transform3d::at(Num::from(at) * 3 - 3, 0, 0), Npc(at)));
            }
        });
        labels(scene);
    });
    Shown::of(game, [1280, 720], 1.0)
}

impl Shown {
    fn asked(&self) -> Asked {
        self.game.screen.value::<Asked>().expect("a count")
    }
}

#[test]
fn a_button_over_a_thing_keeps_its_press_when_another_label_goes() {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn talk(
        mut ui: Ui<'_>,
        npcs: Query<'_, (Entity, &Npc)>,
        time: Frame,
        mut asked: Screen<'_, Asked>,
    ) {
        for (npc, it) in &npcs {
            if it.0 > 0 || time.tick.number().0 == 0 {
                ui.over(npc, |ui| {
                    if ui.button(format!("Talk {}", it.0)).clicked() {
                        asked.0[usize::from(it.0)] += 1;
                    }
                });
            }
        }
    }
    let mut shown = street(|scene| {
        scene.each_frame(talk);
    });
    let at = Some(shown.middle("Talk 1"));
    let contact = Contact::Pointer(0);
    shown.event(Event::Press {
        contact,
        position: at,
        intent: None,
    });
    shown.game.step().expect("a tick, and the first is gone");
    shown.pictures(2);
    shown.event(Event::Release(contact, at));
    shown.pictures(2);
    assert_eq!(shown.asked().0, [0, 1, 0]);
}

#[test]
fn two_labels_over_one_thing_have_a_button_each() {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn both(mut ui: Ui<'_>, npcs: Query<'_, (Entity, &Npc)>, mut asked: Screen<'_, Asked>) {
        for (npc, it) in &npcs {
            let own = &mut asked.0[usize::from(it.0)];
            ui.over(npc, |ui| *own += u32::from(ui.button("Talk").clicked()));
        }
        for (npc, it) in &npcs {
            let said = &mut asked.1;
            ui.over(npc, |ui| {
                let trade = format!("Trade {}", it.0);
                *said += u32::from(ui.button(trade).clicked());
            })
            .raised(1.0);
        }
    }
    let mut shown = street(|scene| {
        scene.each_frame(both);
    });
    shown.click(0, "Trade 1");
    assert_eq!((shown.asked().0, shown.asked().1), ([0; 3], 1));
}

#[test]
fn a_reader_finds_every_text_again_when_a_label_goes() {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn names(mut ui: Ui<'_>, npcs: Query<'_, (Entity, &Npc)>, time: Frame) {
        for (npc, it) in &npcs {
            if it.0 > 0 || time.tick.number().0 == 0 {
                ui.over(npc, |ui| ui.text(format!("Name {}", it.0)));
                ui.over(npc, |ui| ui.text(format!("Trade {}", it.0)))
                    .raised(1.0);
            }
        }
        ui.top_left(|ui| ui.text("Gold"));
    }
    let mut shown = street(|scene| {
        scene.each_frame(names);
    });
    let said = |shown: &Shown| {
        let interface = shown.game.screen.interface.borrow();
        let parts = shown.display.spoken(&interface, true).parts;
        let said = parts.into_iter().map(|part| (part.id, part.words));
        said.collect::<std::collections::BTreeMap<_, _>>()
    };
    let mut before = said(&shown);
    assert_eq!(before.len(), 7, "each has a number of its own: {before:?}");
    shown.game.step().expect("a tick, and the first is gone");
    shown.pictures(2);
    before.retain(|_, words| !words.ends_with('0'));
    assert_eq!(said(&shown), before);
}
