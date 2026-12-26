//! Sliding, scrolling and holding, on the display a player has.

use std::time::Duration;

use thrum_app::KeyCode;
use thrum_ui::{Contact, Event};

use super::super::{Display, Identity, OutputMetrics, layout::Part};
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
pub(super) struct Shown {
    pub(super) game: TestGame,
    pub(super) display: Display,
    extent: [u32; 2],
    pub(super) now: Duration,
}

impl Shown {
    fn new(frame: fn(Ui<'_>, Screen<'_, Held>), extent: [u32; 2], density: f64) -> Self {
        let game = Game::new("Reach").scene(move |scene: &mut Scene| {
            scene.each_frame(frame);
        });
        Self::of(game, extent, density)
    }

    pub(super) fn of(game: Game, extent: [u32; 2], density: f64) -> Self {
        let mut shown = Self::fresh(game, extent, density);
        shown.pictures(2);
        shown
    }

    /// One that has shown nothing yet.
    pub(super) fn fresh(game: Game, extent: [u32; 2], density: f64) -> Self {
        let mut game = game.test().expect("test fixture");
        game.hosted = true;
        let mut display = Display::new(&game.theme).expect("interface");
        display.output(OutputMetrics {
            extent,
            density,
            insets: [0.0; 4],
        });
        Self {
            game,
            display,
            extent,
            now: Duration::ZERO,
        }
    }

    pub(super) fn pictures(&mut self, count: u32) {
        for _ in 0..count {
            self.picture(0.0);
        }
    }

    /// Draw and show one picture, so many seconds after the last for what moves and fades.
    pub(super) fn picture(&mut self, seconds: f32) {
        self.now += Duration::from_millis(16);
        self.display.hold_on(self.now, &mut self.game);
        self.game.draw(seconds).expect("a picture");
        self.game.submit_screen_picture();
        let mut interface = self.game.screen.interface.borrow_mut();
        self.display
            .paint(self.extent, &interface.submitted, None, |_| {});
        self.display.submitted(&mut interface, self.now);
    }

    /// Let what scrolls come to rest.
    pub(super) fn settle(&mut self) {
        let mut before = f64::NAN;
        while self.scrolled().to_bits() != before.to_bits() {
            before = self.scrolled();
            self.now += Duration::from_millis(80);
            self.pictures(1);
        }
    }

    pub(super) fn event(&mut self, event: Event<KeyCode>) {
        self.now += Duration::from_millis(8);
        self.display.route(event, self.now, &mut self.game);
    }

    pub(super) fn pad(&mut self, intent: PadIntent) {
        self.display
            .route_pad(intent, true, self.now, &mut self.game);
        self.pictures(1);
        self.display
            .route_pad(intent, false, self.now, &mut self.game);
        self.pictures(1);
    }

    fn drag(&mut self, contact: Contact<KeyCode>, from: [f64; 2], to: [f64; 2]) {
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
    pub(super) fn focus_seen(&self) -> bool {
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

#[derive(Actions)]
struct Play {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER)]
    throw: Button,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
}

#[derive(Resource, Default)]
struct Thrown(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
fn count(inputs: Inputs<'_, Play>, mut thrown: ResMut<'_, Thrown>) {
    thrown.0 += u32::from(inputs.of(Player::FIRST).throw.presses);
}

impl Shown {
    pub(super) fn key(&mut self, code: KeyCode) {
        for down in [true, false] {
            self.event(thrum_app::interface_key(code, down, false, false));
            self.pictures(1);
        }
    }

    pub(super) fn middle(&self, label: &str) -> [f64; 2] {
        let id = {
            let interface = self.game.screen.interface.borrow();
            let mut controls = interface.controls();
            controls
                .find(|control| control.label == label)
                .map(|control| control.id)
        };
        let id = id.unwrap_or_else(|| panic!("no {label} here"));
        let node = self.display.identities[&Identity::Control(id, 0)];
        let at = self.display.router.bounds(node).expect("its box");
        [0, 1].map(|axis| at.origin[axis] + at.size[axis] / 2.0)
    }

    /// Press a button of the mouse over a control and let it go, as a window or a page reports it.
    pub(super) fn click(&mut self, button: u16, label: &str) {
        self.click_at(button, self.middle(label));
    }

    pub(super) fn click_at(&mut self, button: u16, at: [f64; 2]) {
        let contact = Contact::Pointer(button);
        self.event(Event::Press {
            contact,
            position: Some(at),
            intent: None,
        });
        self.pictures(1);
        self.event(Event::Release(contact, Some(at)));
        self.pictures(2);
    }

    pub(super) fn reads(&mut self, label: &str) -> String {
        self.game.screen().shown(label).expect("an action")
    }
}

#[test]
fn a_mouse_button_is_the_answer_to_an_action_that_waits() {
    let game = Game::new("Reach")
        .resource(Thrown::default())
        .scene(|scene: &mut Scene| {
            scene.rules(count);
            scene.pause_menu(PauseMenu::new());
        });
    let mut shown = Shown::of(game, [1280, 720], 1.0);
    shown.key(KeyCode::Escape);
    for page in ["Options", "Controls"] {
        shown.game.screen().click(page).expect(page);
        shown.pictures(2);
    }
    let asks = "Press a key or a button";
    shown.click(0, "Throw");
    assert_eq!(shown.reads("Throw"), asks);
    shown.key(KeyCode::KeyF);
    assert_eq!(shown.reads("Throw"), "F, RT");

    // Back on the mouse. What is under the pointer takes no focus and is not pressed as well.
    shown.click(0, "Throw");
    let (focus, over) = (shown.display.router.focus(), shown.middle("Jump"));
    shown.event(Event::Hover(over));
    shown.pictures(1);
    assert_eq!(shown.display.router.focus(), focus);
    shown.click(0, "Jump");
    assert_eq!(shown.reads("Throw"), "Left click, RT");
    assert_eq!(shown.reads("Jump"), "Space, A");
    shown.click(0, "Jump");
    shown.click(1, "Back");
    assert_eq!(shown.reads("Jump"), "Right click, A");

    // A stick takes no mouse button, so a click on another action asks for that one instead.
    shown.click(0, "Go");
    shown.click(0, "Jump");
    assert_eq!(shown.reads("Go"), "WASD, Left stick");
    assert_eq!(shown.reads("Jump"), asks);
    for _ in 0..3 {
        shown.key(KeyCode::Escape);
    }

    // The game has each press once, and none of those that the menu took.
    assert!(!shown.game.screen().has_text("Paused"));
    // The menu's hold on the game ends with a tick and the picture of it.
    for _ in 0..2 {
        shown.game.step().expect("a tick");
        shown.pictures(1);
    }
    for thrown in 1..=2 {
        shown.click_at(0, [640.0, 360.0]);
        shown.game.step().expect("a tick");
        let seen = shown.game.resource::<Thrown>().expect("a count").0;
        assert_eq!(seen, thrown);
    }
}
