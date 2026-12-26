//! Where the focus begins on a menu that fades or slides in, for a pad, for the keys of a test with
//! no window, and for the game itself.

use super::reach::Shown;
use crate::{self as thrum, frame::pad::PadIntent};
use thrum::prelude::*;

#[derive(Clone, Copy, Default)]
struct Pressed([u32; 3]);

type Frame = fn(Ui<'_>, Screen<'_, Pressed>);

fn buttons(ui: &mut Ui<'_>, pressed: &mut Pressed, names: &[(usize, &str)]) {
    for (at, name) in names {
        pressed.0[*at] += u32::from(ui.button(*name).clicked());
    }
}

/// What is new fades in over what stands still.
fn fades(mut ui: Ui<'_>, mut pressed: Screen<'_, Pressed>) {
    let new = ui.arriving("menu");
    ui.page("Hollow", |ui| {
        ui.column(|ui| buttons(ui, &mut pressed, &[(0, "Play"), (1, "Options")]))
            .alpha(new);
        buttons(ui, &mut pressed, &[(2, "Quit")]);
    });
}

/// It comes in from beyond the edge of the picture.
fn slides(mut ui: Ui<'_>, mut pressed: Screen<'_, Pressed>) {
    let new = ui.arriving("menu");
    ui.page("Hollow", |ui| {
        ui.column(|ui| buttons(ui, &mut pressed, &[(0, "Play"), (1, "Options")]))
            .offset([3000.0 * (new - 1.0), 0.0]);
        buttons(ui, &mut pressed, &[(2, "Quit")]);
    });
}

/// One after another, the first one last of all.
fn one_by_one(mut ui: Ui<'_>, mut pressed: Screen<'_, Pressed>) {
    let new = ui.arriving("menu");
    ui.page("Hollow", |ui| {
        for (at, name) in [(0, "Play"), (1, "Options"), (2, "Quit")] {
            let after = 0.6 - 0.3 * at as f32;
            ui.row(|ui| buttons(ui, &mut pressed, &[(at, name)]))
                .alpha((new - after).max(0.0));
        }
    });
}

/// The first is never seen, and the second stands beyond the edge.
fn never(mut ui: Ui<'_>, mut pressed: Screen<'_, Pressed>) {
    ui.page("Hollow", |ui| {
        ui.row(|ui| buttons(ui, &mut pressed, &[(0, "Faded")]))
            .alpha(0.0);
        ui.row(|ui| buttons(ui, &mut pressed, &[(1, "Away")]))
            .offset([5000.0, 0.0]);
        buttons(ui, &mut pressed, &[(2, "Here")]);
    });
}

/// Its best button goes away once it has been pressed.
fn goes(mut ui: Ui<'_>, mut pressed: Screen<'_, Pressed>) {
    let left = ui.ease("claim", if pressed.0[0] == 0 { 1.0 } else { 0.0 });
    ui.page("Hollow", |ui| {
        ui.row(|ui| buttons(ui, &mut pressed, &[(0, "Claim")]))
            .alpha(left);
        buttons(ui, &mut pressed, &[(1, "Next"), (2, "Quit")]);
    });
}

fn game(frame: Frame) -> Game {
    Game::new("Hollow").scene(move |scene: &mut Scene| {
        scene.each_frame(frame);
    })
}

fn pressed(game: &crate::TestGame) -> [u32; 3] {
    game.screen.value::<Pressed>().expect("a count").0
}

impl Shown {
    /// The name of what has the focus, which the game and what is drawn agree about.
    fn on(&self) -> Option<String> {
        let interface = self.game.screen.interface.borrow();
        assert_eq!(interface.focus, self.display.focused(), "one focus");
        let mut controls = interface.controls();
        controls
            .find(|control| Some(control.id) == interface.focus)
            .map(|control| control.label.clone())
    }

    /// Pictures of a sixtieth of a second each, with the focus as it is after each.
    fn lasts(&mut self, count: u32) -> Vec<Option<String>> {
        let each = |_| {
            self.picture(1.0 / 60.0);
            self.on()
        };
        (0..count).map(each).collect()
    }
}

#[test]
fn a_menu_that_comes_in_begins_on_its_first_button_for_a_pad_and_for_a_test() {
    let comes_in: [Frame; 3] = [fades, slides, one_by_one];
    for frame in comes_in {
        let mut shown = Shown::of(game(frame), [1280, 720], 1.0);
        let focus = shown.lasts(60);
        assert_eq!(focus.last().unwrap().as_deref(), Some("Play"));
        shown.pad(PadIntent::Activate);
        assert_eq!(pressed(&shown.game), [1, 0, 0]);

        let mut alone = game(frame).test().expect("a game");
        for _ in 0..60 {
            alone.screen().advance(seconds(0.016)).expect("a picture");
        }
        alone.screen().key(Key::Enter, true);
        alone.screen().key(Key::Enter, false);
        alone.screen().picture(true).expect("a picture");
        assert_eq!(pressed(&alone), [1, 0, 0]);
    }
    // One that only fades is there from its second picture on, and nothing has the focus before it.
    let mut shown = Shown::fresh(game(fades), [1280, 720], 1.0);
    let focus = shown.lasts(3);
    let play = Some("Play".to_owned());
    assert_eq!(focus, [None, play.clone(), play]);
}

#[test]
fn a_player_who_has_moved_on_keeps_the_focus() {
    let mut shown = Shown::fresh(game(one_by_one), [1280, 720], 1.0);
    let mut focus = None;
    while focus.is_none() {
        focus = shown.lasts(1).remove(0);
    }
    assert_eq!(focus.as_deref(), Some("Quit"), "it is in sight first");
    while shown.on().as_deref() != Some("Options") {
        shown.lasts(1);
    }
    shown.pad(PadIntent::Down);
    assert_eq!(shown.on().as_deref(), Some("Quit"));
    let after = shown.lasts(60);
    assert!(after.iter().all(|on| on.as_deref() == Some("Quit")));
}

#[test]
fn what_is_never_seen_never_has_the_focus() {
    let mut shown = Shown::of(game(never), [1280, 720], 1.0);
    assert_eq!(shown.on().as_deref(), Some("Here"));
    shown.pad(PadIntent::Up);
    shown.pad(PadIntent::Activate);
    assert_eq!(pressed(&shown.game), [0, 0, 1]);
    let mut alone = game(never).test().expect("a game");
    for key in [Key::Tab, Key::Up, Key::Enter] {
        alone.screen().picture(true).expect("a picture");
        alone.screen().picture(true).expect("a picture");
        alone.screen().key(key, true);
        alone.screen().key(key, false);
    }
    alone.screen().picture(true).expect("a picture");
    assert_eq!(pressed(&alone), [0, 0, 1]);
}

#[test]
fn a_button_that_fades_away_hands_the_focus_to_the_next() {
    let mut shown = Shown::of(game(goes), [1280, 720], 1.0);
    assert_eq!(shown.on().as_deref(), Some("Claim"));
    shown.pad(PadIntent::Activate);
    let focus = shown.lasts(60);
    assert_eq!(focus.last().unwrap().as_deref(), Some("Next"));
    shown.pad(PadIntent::Activate);
    assert_eq!(pressed(&shown.game), [1, 1, 0]);
}
