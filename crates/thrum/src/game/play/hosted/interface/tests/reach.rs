//! Sliding, scrolling and holding, on the display a player has.

use std::time::Duration;

use thrum_ui::{Contact, Event};

use super::super::{Display, OutputMetrics, layout::Part};
use crate::{self as thrum, TestGame, frame::pad::PadIntent};
use thrum::prelude::*;

#[derive(Clone, Copy, Default)]
struct Held {
    levels: [f32; 3],
    on: bool,
    pressed: Option<usize>,
}

fn long(mut ui: Ui<'_>, mut held: Screen<'_, Held>) {
    let held = &mut *held;
    ui.modal("Options", |ui| {
        for (at, level) in held.levels.iter_mut().enumerate() {
            ui.slider(format!("Level {at}"), level, 0.0..=1.0);
        }
        ui.toggle("Subtitles", &mut held.on);
        for at in 0..14 {
            if ui.button(format!("Page {at}")).clicked() {
                held.pressed = Some(at);
            }
        }
    });
}

/// A game on a display, drawn and worked a picture at a time.
struct Shown {
    game: TestGame,
    display: Display,
    extent: [u32; 2],
    now: Duration,
}

impl Shown {
    fn new(frame: fn(Ui<'_>, Screen<'_, Held>), extent: [u32; 2], density: f64) -> Self {
        let mut game = Game::new("Reach")
            .scene(move |scene: &mut Scene| {
                scene.each_frame(frame);
            })
            .test()
            .expect("test fixture");
        game.hosted = true;
        let mut display = Display::new(&game.theme).expect("interface");
        display.output(OutputMetrics {
            extent,
            density,
            insets: [0.0; 4],
        });
        let mut shown = Self {
            game,
            display,
            extent,
            now: Duration::ZERO,
        };
        shown.pictures(2);
        shown
    }

    fn pictures(&mut self, count: u32) {
        for _ in 0..count {
            self.now += Duration::from_millis(16);
            self.display.hold_on(self.now, &mut self.game);
            self.game.screen().picture(true).expect("a picture");
            let interface = self.game.screen.interface.borrow();
            self.display
                .paint(self.extent, &interface.submitted, None, |_| {})
                .expect("paint");
            self.display.submitted(interface.focus, self.now);
        }
    }

    /// Let what scrolls come to rest.
    fn settle(&mut self) {
        let mut before = f64::NAN;
        while self.scrolled().to_bits() != before.to_bits() {
            before = self.scrolled();
            self.now += Duration::from_millis(80);
            self.pictures(1);
        }
    }

    fn event(&mut self, event: Event<thrum_app::KeyCode>) {
        self.now += Duration::from_millis(8);
        self.display.route(event, self.now, &mut self.game);
    }

    fn pad(&mut self, intent: PadIntent) {
        self.display
            .route_pad(intent, true, self.now, &mut self.game);
        self.pictures(1);
        self.display
            .route_pad(intent, false, self.now, &mut self.game);
        self.pictures(1);
    }

    fn drag(&mut self, contact: Contact<thrum_app::KeyCode>, from: [f64; 2], to: [f64; 2]) {
        self.event(Event::Press {
            contact,
            position: Some(from),
            intent: None,
        });
        for step in 1..=8 {
            let along =
                |axis: usize| (to[axis] - from[axis]).mul_add(f64::from(step) / 8.0, from[axis]);
            self.event(Event::Move(contact, [along(0), along(1)]));
            self.pictures(1);
        }
        // A finger that rests before it lifts throws nothing.
        self.now += Duration::from_millis(200);
        self.event(Event::Release(contact, Some(to)));
        self.pictures(2);
    }

    fn level(&mut self, at: usize) -> String {
        let label = format!("Level {at}");
        self.game.screen().shown(&label).expect("a slider")
    }

    fn track(&self, at: usize) -> [f64; 4] {
        let mut tracks = self.display.placed.grips.iter().filter_map(|grip| {
            if let Part::Track(track) = grip.part {
                Some(track)
            } else {
                None
            }
        });
        tracks.nth(at).expect("a slider's track")
    }

    fn scrolled(&self) -> f64 {
        self.display.placed.bands[0].at
    }

    /// Whether the control that keys work is wholly in sight.
    fn focus_seen(&self) -> bool {
        let id = self.display.router.focus().expect("a focused control");
        let bounds = self.display.router.bounds(id).expect("its box");
        let [_, y, _, high] = self.display.placed.bands[0].view;
        bounds.origin[1] >= y - 1.0 && bounds.origin[1] + bounds.size[1] <= y + high + 1.0
    }
}

const PHONE: ([u32; 2], f64) = ([2532, 1170], 3.0);

#[test]
fn a_pad_alone_goes_down_a_long_menu_and_back_with_its_line_in_sight() {
    for (extent, density) in [([960, 540], 1.0), PHONE] {
        let mut shown = Shown::new(long, extent, density);
        assert!(!shown.display.placed.bands.is_empty(), "{extent:?}");
        for _ in 0..17 {
            shown.pad(PadIntent::Down);
            shown.settle();
            assert!(shown.focus_seen(), "{extent:?}");
        }
        assert!(shown.scrolled() > 0.0, "{extent:?}");
        shown.pad(PadIntent::Activate);
        assert_eq!(
            shown
                .game
                .screen
                .value::<Held>()
                .and_then(|held| held.pressed),
            Some(13),
            "{extent:?}"
        );
        for _ in 0..17 {
            shown.pad(PadIntent::Up);
            shown.settle();
            assert!(shown.focus_seen(), "{extent:?}");
        }
        assert_eq!(shown.scrolled().to_bits(), 0.0_f64.to_bits());
        shown.pad(PadIntent::Right);
        assert_eq!(shown.level(0), "5%");
    }
}

#[test]
fn a_column_stops_where_a_row_begins_with_the_heading_over_it() {
    // Four rows of 44 points, 8 apart, with a heading over the third.
    let rows = [0.0, 52.0, 130.0, 182.0].map(|top| (0, [top, top + 44.0]));
    let to = |row, at| super::super::reach::in_sight(&rows, row, 96.0, at);
    let walk = [(1, 0.0, 0.0), (2, 0.0, 104.0), (3, 104.0, 130.0)];
    let back = [(2, 130.0, 104.0), (1, 104.0, 52.0), (0, 52.0, 0.0)];
    for (row, at, there) in walk.into_iter().chain(back) {
        assert_eq!(
            to(row, at).to_bits(),
            f64::to_bits(there),
            "{row} from {at}"
        );
    }
}

#[test]
fn a_direction_held_on_the_pad_goes_on_and_stops_when_let_go() {
    let mut shown = Shown::new(long, [1280, 720], 1.0);
    let game = &mut shown.game;
    shown
        .display
        .route_pad(PadIntent::Right, true, shown.now, game);
    shown.pictures(1);
    assert_eq!(shown.level(0), "5%");
    shown.pictures(60);
    let held: i32 = shown.level(0).trim_end_matches('%').parse().unwrap();
    assert!((25..=60).contains(&held), "{held}");
    shown
        .display
        .route_pad(PadIntent::Right, false, shown.now, &mut shown.game);
    shown.pictures(60);
    assert_eq!(shown.level(0), format!("{held}%"));
}

#[test]
fn a_pointer_puts_a_slider_where_it_is_and_drags_it_on() {
    let mut shown = Shown::new(long, [1280, 720], 1.0);
    let [x, y, wide, high] = shown.track(1);
    let middle = y + high / 2.0;
    shown.drag(
        Contact::Pointer(0),
        [x + wide * 0.25, middle],
        [x + wide * 0.75, middle],
    );
    assert_eq!(shown.level(1), "75%");
    // Past the end it stays at the end, and it lets go with the button.
    shown.drag(
        Contact::Pointer(0),
        [x + wide * 0.75, middle],
        [x + wide * 3.0, middle + 200.0],
    );
    shown.event(Event::Hover([x, middle]));
    shown.pictures(1);
    assert_eq!(shown.level(1), "100%");
}

#[test]
fn a_finger_slides_across_and_scrolls_up_and_down() {
    let (extent, density) = PHONE;
    let mut shown = Shown::new(long, extent, density);
    let [x, y, wide, high] = shown.track(1);
    let from = [x + wide * 0.5, y + high / 2.0];
    shown.drag(Contact::Touch(7), from, [from[0] + 6.0, from[1] - 300.0]);
    assert!(
        (shown.scrolled() - 300.0).abs() < 3.0,
        "the list stays under the finger: {}",
        shown.scrolled()
    );
    assert_eq!(shown.level(1), "0%");
    // What the game shows for a finger, it shows after one that only touched a menu.
    assert_eq!(shown.game.screen.input.device, Device::Touch);
    assert!(
        shown
            .game
            .screen
            .value::<Held>()
            .and_then(|held| held.pressed)
            .is_none()
    );
    shown.drag(Contact::Touch(8), from, [from[0], from[1] + 500.0]);
    assert_eq!(shown.scrolled().to_bits(), 0.0_f64.to_bits());
    let track = shown.track(1);
    let at = [track[0] + track[2] * 0.1, track[1] + track[3] / 2.0];
    shown.drag(
        Contact::Touch(9),
        at,
        [track[0] + track[2] * 0.8, at[1] + 20.0],
    );
    assert_eq!(shown.level(1), "80%");
}

#[test]
fn a_wheel_scrolls_and_what_is_out_of_sight_cannot_be_pressed() {
    let (extent, density) = PHONE;
    let mut shown = Shown::new(long, extent, density);
    let middle = [f64::from(extent[0]) / 2.0, f64::from(extent[1]) / 2.0];
    shown.event(Event::Scroll(middle, [0.0, -200.0]));
    shown.pictures(1);
    let on_its_way = shown.scrolled();
    assert!(on_its_way > 0.0 && on_its_way < 600.0, "{on_its_way}");
    shown.pictures(60);
    assert!((shown.scrolled() - 600.0).abs() < 2.0);
    // The rows that went under the title are still there for the keys, not for a pointer.
    let id = shown
        .display
        .router
        .focus()
        .expect("the first slider keeps the focus");
    let bounds = shown.display.router.bounds(id).expect("its box");
    let at = [bounds.origin[0] + 20.0, bounds.origin[1] + 20.0];
    shown.drag(Contact::Pointer(0), at, at);
    assert_eq!(shown.level(0), "0%");
    shown.pad(PadIntent::Down);
    shown.pictures(30);
    assert!(shown.focus_seen());
}

fn read(mut ui: Ui<'_>, _: Screen<'_, Held>) {
    ui.page("Credits", |ui| {
        for at in 0..60 {
            ui.text(format!("Somebody number {at}"));
        }
    });
}

#[test]
fn a_page_of_words_alone_is_read_with_keys_too() {
    let mut shown = Shown::new(read, [1280, 720], 1.0);
    shown.pad(PadIntent::Down);
    shown.settle();
    let first = shown.scrolled();
    assert!(first > 100.0, "{first}");
    for _ in 0..12 {
        shown.pad(PadIntent::Down);
        shown.settle();
    }
    let band = &shown.display.placed.bands[0];
    assert_eq!(band.at.to_bits(), band.most.round().to_bits());
    for _ in 0..14 {
        shown.pad(PadIntent::Up);
        shown.settle();
    }
    assert_eq!(shown.scrolled().to_bits(), 0.0_f64.to_bits());
}
