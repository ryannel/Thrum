//! Rows, grids, slots, lists and maps, as a player with a pad, a pointer or a finger finds them.

use thrum_app::KeyCode;
use thrum_ui::{Contact, Event};

use super::super::{Draw, Identity, art::Art};
use super::reach::Shown;
use crate::{self as thrum, frame::pad::PadIntent};
use thrum::prelude::*;

const ICON: SpriteAsset = SpriteAsset::new("items/lantern");
const PLAN: SpriteAsset = SpriteAsset::new("maps/cellar");

#[derive(Clone, Copy, Default)]
struct Bag {
    pressed: Option<usize>,
    bought: Option<usize>,
}

fn bag(mut ui: Ui<'_>, mut bag: Screen<'_, Bag>) {
    ui.modal("Bag", |ui| {
        ui.row(|ui| {
            ui.grid(4, |ui| {
                for at in 0..12 {
                    let slot = ui.slot(Some(ICON)).key(at).called(format!("Slot {at}"));
                    if slot.count(3).clicked() {
                        bag.pressed = Some(at);
                    }
                }
            });
            ui.column(|ui| {
                ui.image(ICON).size(80.0);
                ui.text("Burns all night");
                ui.button("Drop");
            });
        });
        ui.button("Close");
    });
}

fn shop(mut ui: Ui<'_>, mut bag: Screen<'_, Bag>) {
    ui.modal("Shop", |ui| {
        ui.list(180.0, |ui| {
            for at in 0..20 {
                let name = format!("Ware {at}");
                let tile = ui.tile(name.as_str(), |ui| {
                    ui.row(|ui| {
                        ui.image(ICON);
                        ui.text(name.as_str());
                        ui.space();
                        ui.text("12");
                    });
                });
                if tile.clicked() {
                    bag.bought = Some(at);
                }
            }
        });
        ui.button("Leave");
    });
}

/// Every picture that a game is likely played at, a tall phone and a small window among them.
const PICTURES: [([u32; 2], f64); 5] = [
    ([1280, 720], 1.0),
    ([3456, 2234], 2.0),
    ([2532, 1170], 3.0),
    ([1170, 2532], 3.0),
    ([640, 360], 1.0),
];

impl Shown {
    fn with_art(frame: fn(Ui<'_>, Screen<'_, Bag>), extent: [u32; 2], density: f64) -> Self {
        let game = Game::new("Bag").scene(move |scene: &mut Scene| {
            scene.each_frame(frame);
        });
        let mut shown = Self::of(game, extent, density);
        shown.display.art = Art::of(&[(ICON, [128.0, 128.0]), (PLAN, [256.0, 256.0])]);
        shown.display.canvas = None;
        shown.pictures(2);
        shown
    }

    fn state<T: Copy + Send + 'static>(&self) -> T {
        self.game.screen.value::<T>().expect("a screen value")
    }

    /// The box of a control, and whether it has the focus.
    fn control(&self, label: &str) -> ([f64; 4], bool) {
        let interface = self.game.screen.interface.borrow();
        let mut controls = interface.controls();
        let control = controls.find(|control| control.label == label);
        let control = control.unwrap_or_else(|| panic!("no {label} here"));
        let place = self.display.place_of_control(control.id).expect("its box");
        (place, interface.focus == Some(control.id))
    }
}

#[test]
fn a_grid_stands_in_even_rows_and_a_pad_goes_through_it_as_an_eye_does() {
    for (extent, density) in PICTURES {
        let mut shown = Shown::with_art(bag, extent, density);
        let slots: Vec<_> = (0..12)
            .map(|at| shown.control(&format!("Slot {at}")).0)
            .collect();
        for (at, [x, y, wide, high]) in slots.iter().copied().enumerate() {
            assert!((wide - high).abs() < 1.0, "{extent:?}: a slot is square");
            assert!((x - slots[at % 4][0]).abs() < 1.0, "{extent:?}: columns");
            assert!(
                (y - slots[at / 4 * 4][1]).abs() < 1.0,
                "{extent:?}: rows {slots:?}"
            );
        }
        assert!(
            shown.control("Slot 0").1,
            "{extent:?}: it begins at the first"
        );
        shown.pad(PadIntent::Down);
        shown.pad(PadIntent::Right);
        assert!(shown.control("Slot 5").1, "{extent:?}");
        shown.pad(PadIntent::Activate);
        assert_eq!(shown.state::<Bag>().pressed, Some(5), "{extent:?}");
        // What is beside a grid is one press away, and the way back is where one came from.
        for _ in 0..3 {
            shown.pad(PadIntent::Right);
        }
        let beside = shown.control("Drop").1;
        if extent[0] > extent[1] {
            assert!(beside, "{extent:?}");
            shown.pad(PadIntent::Left);
        }
        for _ in 0..4 {
            shown.pad(PadIntent::Down);
        }
        assert!(shown.control("Close").1, "{extent:?}");
        assert!(shown.display.placed.cut.is_empty(), "{extent:?}");
    }
}

#[test]
fn a_test_with_no_window_goes_through_a_grid_as_a_window_does() {
    let game = Game::new("Bag").scene(|scene: &mut Scene| scene.each_frame(bag));
    let mut game = game.test().expect("a game");
    let press = |game: &mut crate::TestGame, key: Key| {
        game.screen().key(key, true);
        game.screen().key(key, false);
        game.screen().picture(true).expect("a picture");
    };
    game.screen().picture(true).expect("a picture");
    for key in [Key::Down, Key::Right, Key::Enter] {
        press(&mut game, key);
    }
    assert_eq!(game.screen.value::<Bag>().expect("a bag").pressed, Some(5));
    for key in [
        Key::Right,
        Key::Right,
        Key::Right,
        Key::Right,
        Key::Down,
        Key::Left,
    ] {
        press(&mut game, key);
    }
    let on = |label| {
        game.screen.interface.borrow().controls().any(|control| {
            control.label == label && Some(control.id) == game.screen.interface.borrow().focus
        })
    };
    assert!(
        on("Close"),
        "the way down from beside the grid, and nothing is left of it"
    );
}

#[test]
fn names_over_one_another_leave_the_nearer_one_to_read() {
    fn two(mut ui: Ui<'_>, _: Screen<'_, Bag>) {
        ui.over([0.0, 0.0, 2.0], |ui| ui.text("Moth queen"));
        ui.over([0.1, 0.0, 0.0], |ui| ui.text("Dust moth"));
        ui.over([4.0, 0.0, 0.0], |ui| ui.text("Lamp moth"));
    }
    let game = Game::new("Names").scene(|scene: &mut Scene| {
        scene.camera(Camera3d::looking_at([0.0, 0.0, 9.0], [0.0; 3]));
        scene.each_frame(two);
    });
    let shown = Shown::of(game, [1280, 720], 1.0);
    let clear = |words| {
        let interface = shown.game.screen.interface.borrow();
        let mut groups = interface.submitted.iter();
        let group = groups.position(|group| group.elements.iter().any(|one| one.says(words)));
        let (_, index) = shown.display.order[group.expect("a label")];
        shown
            .display
            .labels
            .clear_of(index)
            .expect("in the picture")
    };
    assert_eq!(clear("Moth queen").to_bits(), 1.0_f32.to_bits());
    assert_eq!(clear("Lamp moth").to_bits(), 1.0_f32.to_bits());
    assert!((0.05..0.3).contains(&clear("Dust moth")));
}

#[test]
fn a_list_has_what_the_pad_chooses_in_sight_and_a_pointer_presses_only_what_is() {
    for (extent, density) in PICTURES {
        let mut shown = Shown::with_art(shop, extent, density);
        let [list] = &shown.display.placed.bands[..] else {
            panic!("{extent:?}: one list scrolls");
        };
        let [left, top, _, high] = list.view;
        // The one that begins under the list's edge is not there for a finger, and the one over it is.
        let under = [left + 20.0, top + high + 6.0];
        shown.click_at(0, under);
        assert_eq!(shown.state::<Bag>().bought, None, "{extent:?}");
        shown.click_at(0, [left + 20.0, top + 20.0]);
        assert_eq!(shown.state::<Bag>().bought, Some(0), "{extent:?}");

        for _ in 0..12 {
            shown.pad(PadIntent::Down);
            shown.settle();
            assert!(shown.focus_seen(), "{extent:?}");
        }
        shown.pad(PadIntent::Activate);
        assert_eq!(shown.state::<Bag>().bought, Some(12), "{extent:?}");
        // What stands on a tile is clipped with it at the edge of the list.
        let inside = |item: &&super::super::Item| matches!(item.key, Identity::Element(..));
        let mut drawn = shown.display.placed.over.iter().filter(inside);
        assert!(drawn.any(|item| item.shown.clip.is_some()));
    }
}

fn hotbar(mut ui: Ui<'_>, _: Screen<'_, Bag>) {
    ui.bottom_center(|ui| {
        ui.row(|ui| {
            for at in 0..10 {
                let full = (at < 4).then_some(ICON);
                ui.slot(full).key(at).selected(at == 1).cooling(0.4);
            }
        });
    });
}

#[test]
fn a_hotbar_stands_in_even_rows_inside_every_picture() {
    for (extent, density) in PICTURES {
        let shown = Shown::with_art(hotbar, extent, density);
        let slots: Vec<_> = shown
            .display
            .placed
            .items
            .iter()
            .filter(|item| matches!(item.draw, Draw::Button { .. }))
            .map(|item| item.rect)
            .collect();
        assert_eq!(slots.len(), 10, "{extent:?}");
        let [first, last] = [slots[0], slots[9]];
        assert!(first[0] >= 0.0 && last[0] + last[2] <= f64::from(extent[0]));
        // A phone held upright has room for five across, and the ten stand in two even rows.
        let upright = extent[1] > extent[0];
        let second = if upright { slots[5] } else { last };
        assert!((slots[4][1] - first[1]).abs() < 1.0, "{extent:?}");
        assert_eq!((second[1] - first[1]).abs() > 1.0, upright, "{extent:?}");
        // Under a finger each has at least the width of one on a phone's display.
        assert!(
            first[2] >= 34.0 * density.min(2.0) * 0.75,
            "{extent:?}: {first:?}"
        );
    }
}

/// What a row says in this test. A frame function takes no more than its parameters.
#[derive(Clone, Copy, Default)]
struct Said(&'static [&'static str]);

#[test]
fn a_row_of_unlike_buttons_breaks_into_lines_that_stay_in_its_panel() {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn answers(mut ui: Ui<'_>, said: Screen<'_, Said>) {
        ui.modal("Oda", |ui| {
            ui.row(|ui| {
                for words in said.0 {
                    ui.button(*words);
                }
            });
            ui.button("Go");
        });
    }
    const ROWS: [&[&str]; 4] = [
        &[
            "Talk to the baker",
            "Look round the shop",
            "Sell",
            "Buy",
            "Trade",
            "Leave",
        ],
        &["Sell everything", "Sell all but one", "1", "5", "10", "25"],
        &["1", "Sell everything I have", "All", "Look around you", "2"],
        &["Attack", "Defend", "Use an item", "Run away"],
    ];
    for (extent, density) in PICTURES {
        for row in ROWS {
            let game = Game::new("Shop").scene(|scene: &mut Scene| {
                scene.each_frame(answers);
            });
            let mut shown = Shown::fresh(game, extent, density);
            shown.game.screen.set_value(Said(row));
            shown.pictures(2);
            let over = &shown.display.placed.over;
            let panel = over
                .iter()
                .find(|item| matches!(item.key, Identity::Panel(..)));
            let [left, _, wide, _] = panel.expect("its panel").rect;
            let buttons = over
                .iter()
                .filter(|item| matches!(item.draw, Draw::Button { .. }));
            for [x, _, width, _] in buttons.map(|item| item.rect) {
                assert!(
                    x >= left && x + width <= left + wide,
                    "{extent:?} {row:?}: {x} {width} in {left} {wide}"
                );
            }
            assert!(shown.display.placed.cut.is_empty(), "{extent:?} {row:?}");
        }
    }
}

fn charted(mut ui: Ui<'_>, _: Screen<'_, Bag>) {
    ui.top_right(|ui| {
        ui.map([10.0, 0.0], 40.0, |map| {
            map.picture(PLAN, [-32.0, -32.0], [32.0, 32.0]);
            map.dot([10.0, 0.0], Color::WHITE).called("Middle");
            map.dot([20.0, 10.0], Color::WHITE).called("North east");
            map.dot([90.0, 0.0], Color::WHITE).called("Off it");
            map.dot([90.0, 0.0], Color::WHITE)
                .kept_on_map()
                .called("Kept");
        })
        .size(160.0);
    });
}

#[test]
fn a_map_has_the_world_with_north_up_and_keeps_only_what_asks_for_it() {
    let shown = Shown::with_art(charted, [1280, 720], 1.0);
    let group = 0;
    let place = |words: &str| {
        let interface = shown.game.screen.interface.borrow();
        let elements = &interface.submitted[group].elements;
        let at = elements.iter().position(|one| one.words() == Some(words))?;
        shown.display.place_of_element(group, at)
    };
    let middle = |[x, y, wide, high]: [f64; 4]| [x + wide / 2.0, y + high / 2.0];
    let here = middle(place("Middle").expect("a dot in the middle"));
    let there = middle(place("North east").expect("a dot beside it"));
    // 160 points show 40 of the world.
    assert!(
        (there[0] - here[0] - 40.0).abs() < 1.5,
        "{here:?} {there:?}"
    );
    assert!(
        (here[1] - there[1] - 40.0).abs() < 1.5,
        "{here:?} {there:?}"
    );
    assert_eq!(place("Off it"), None);
    let kept = middle(place("Kept").expect("a dot at the edge"));
    assert!(
        (60.0..=82.0).contains(&(kept[0] - here[0])),
        "{here:?} {kept:?}"
    );
    assert!((kept[1] - here[1]).abs() < 1.5);
}

fn page(mut ui: Ui<'_>, mut bag: Screen<'_, Bag>) {
    ui.page("Hollow", |ui| {
        ui.button("Play");
        ui.at([1.0, 1.0], |ui| {
            if ui.button("Credits").clicked() {
                bag.pressed = Some(1);
            }
        });
    });
}

#[test]
fn a_free_place_on_a_page_is_in_its_corner_and_the_keys_reach_it() {
    for (extent, density) in PICTURES {
        let mut shown = Shown::with_art(page, extent, density);
        let ([x, y, wide, high], focused) = shown.control("Credits");
        assert!(!focused, "{extent:?}");
        let [right, foot] = extent.map(f64::from);
        assert!(x + wide <= right && x + wide > right * 0.9, "{extent:?}");
        assert!(y + high <= foot && y + high > foot * 0.85, "{extent:?}");
        shown.pad(PadIntent::Down);
        assert!(shown.control("Credits").1, "{extent:?}");
        shown.key(KeyCode::Enter);
        assert_eq!(shown.state::<Bag>().pressed, Some(1), "{extent:?}");
    }
}

fn fading(mut ui: Ui<'_>, mut bag: Screen<'_, Bag>) {
    let half = ui.ease("half", 1.0);
    ui.bottom_left(|ui| {
        ui.row(|ui| {
            ui.button("Gone");
        })
        .alpha(0.0);
        ui.row(|ui| {
            if ui.button("Here").clicked() {
                bag.pressed = Some(2);
            }
        })
        .alpha(0.5 + half * 0.5)
        .grown(1.5);
    });
}

#[test]
fn what_is_moved_and_grown_is_pressed_where_it_is_seen_and_what_has_faded_is_not() {
    let mut shown = Shown::with_art(fading, [1280, 720], 1.0);
    let ids: Vec<_> = {
        let interface = shown.game.screen.interface.borrow();
        interface.controls().map(|control| control.id).collect()
    };
    assert_eq!(shown.display.place_of_control(ids[0]), None);
    let [x, y, wide, high] = shown.display.place_of_control(ids[1]).expect("a button");
    let plate = shown.display.placed.items.iter().find(|item| {
        let own = matches!(item.key, Identity::Control(id, part) if id == ids[1] && part > 0);
        own && matches!(item.draw, Draw::Plate(..))
    });
    let plate = plate.expect("its plate");
    let seen = plate.seen();
    assert!((seen[0] - x).abs() < 2.0 && seen[2] > plate.rect[2] * 1.4);
    let contact = Contact::Touch(1);
    let corner = Some([x + wide - 3.0, y + high - 3.0]);
    shown.event(Event::Press {
        contact,
        position: corner,
        intent: None,
    });
    shown.pictures(1);
    shown.event(Event::Release(contact, corner));
    shown.pictures(2);
    assert_eq!(shown.state::<Bag>().pressed, Some(2));
}
