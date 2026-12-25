//! A name written with a keyboard, with a phone's own, with a pad's sheet of letters and by a reader.

use thrum_app::KeyCode;
use thrum_ui::{Ask, Contact, Event, SpokenRole, TextSource};

use super::super::reader::Reader;
use super::reach::Shown;
use crate::{self as thrum, frame::pad::PadIntent};
use thrum::prelude::*;

#[derive(Clone, Copy, Default)]
struct Me {
    name: Text<24>,
    entered: u32,
    on: bool,
}

type Frame = fn(Ui<'_>, Screen<'_, String>, Screen<'_, Me>);

fn who(mut ui: Ui<'_>, mut name: Screen<'_, String>, mut me: Screen<'_, Me>) {
    let me = &mut *me;
    ui.modal("Who are you?", |ui| {
        if ui
            .field("Name", &mut name)
            .hint("Captain")
            .most(8)
            .entered()
        {
            me.entered += 1;
        }
        ui.image(SpriteAsset::new("hud/anchor"));
        ui.toggle("Subtitles", &mut me.on);
        ui.button("Begin");
    });
    me.name = Text::from(name.as_str());
}

#[derive(Actions)]
struct Play {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Key::Tab, Pad::NORTH)]
    bag: Button,
}

#[derive(Resource, Default)]
struct Walked(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
fn walk(inputs: Inputs<'_, Play>, mut walked: ResMut<'_, Walked>) {
    walked.0 += u32::from(inputs.of(Player::FIRST).go.length() > 0);
}

/// A line to say something in, over play.
fn chat(mut ui: Ui<'_>, mut line: Screen<'_, String>, mut me: Screen<'_, Me>) {
    ui.bottom_left(|ui| {
        if ui.field("Say", &mut line).entered() {
            me.entered += 1;
        }
    });
    me.name = Text::from(line.as_str());
}

impl Shown {
    fn writing(frame: Frame, extent: [u32; 2], density: f64) -> Self {
        let game = Game::new("Who")
            .resource(Walked::default())
            .scene(move |scene: &mut Scene| {
                scene.rules(walk);
                scene.each_frame(frame);
            });
        Self::of(game, extent, density)
    }

    /// Letters as a keyboard gives them: the text, and the press of the key it is on.
    fn types(&mut self, text: &str, code: KeyCode) {
        self.event(Event::Text(text.to_owned(), TextSource::Typed));
        self.key(code);
    }

    fn me(&self) -> Me {
        self.game.screen.value::<Me>().expect("a screen value")
    }
}

#[test]
fn a_keyboard_writes_in_a_menus_field_as_soon_as_it_opens() {
    let mut shown = Shown::writing(who, [1280, 720], 1.0);
    shown.types("A", KeyCode::KeyA);
    shown.types("da", KeyCode::KeyD);
    shown.types(" ", KeyCode::Space);
    assert_eq!((shown.me().name.as_str(), shown.me().entered), ("Ada ", 0));
    shown.types("\u{8}", KeyCode::Backspace);
    shown.key(KeyCode::ArrowLeft);
    shown.types("m", KeyCode::KeyM);
    assert_eq!(shown.me().name.as_str(), "Adma");
    shown.key(KeyCode::Enter);
    assert_eq!(shown.me().entered, 1);
    // The keys that go through a menu still do, and a letter is no key of another control's.
    shown.key(KeyCode::ArrowDown);
    shown.types(" ", KeyCode::Space);
    assert_eq!((shown.me().name.as_str(), shown.me().on), ("Adma", true));
}

#[test]
fn home_and_end_go_to_the_ends_of_a_line_and_work_nothing_else() {
    let lines: [Frame; 2] = [who, chat];
    for frame in lines {
        let mut shown = Shown::writing(frame, [1280, 720], 1.0);
        if !shown.display.open {
            shown.key(KeyCode::Home);
            assert_eq!(shown.me().name.as_str(), "", "nobody writes yet");
            shown.click(0, "Say");
        }
        shown.types("bcd", KeyCode::KeyB);
        shown.key(KeyCode::Home);
        shown.types("a", KeyCode::KeyA);
        shown.key(KeyCode::End);
        shown.types("e", KeyCode::KeyE);
        assert_eq!(shown.me().name.as_str(), "abcde");
    }
}

#[test]
fn what_is_written_over_play_does_not_move_the_hero_and_escape_gives_the_keys_back() {
    let mut shown = Shown::writing(chat, [1280, 720], 1.0);
    let walked = |shown: &Shown| shown.game.resource::<Walked>().expect("a rule's own").0;
    let moved = |shown: &mut Shown| {
        let before = walked(shown);
        shown.event(Event::Text("w".to_owned(), TextSource::Typed));
        shown.event(thrum_app::interface_key(KeyCode::KeyW, true, false, false));
        shown.pictures(1);
        shown.game.step().expect("a tick");
        shown.event(thrum_app::interface_key(KeyCode::KeyW, false, false, false));
        shown.game.step().expect("a tick");
        walked(shown) > before
    };
    assert!(moved(&mut shown));
    assert_eq!(shown.me().name.as_str(), "", "nobody writes yet");
    shown.click(0, "Say");
    assert!(!moved(&mut shown));
    assert_eq!(shown.me().name.as_str(), "w");
    shown.key(KeyCode::Escape);
    assert!(moved(&mut shown));
    assert_eq!(shown.me().name.as_str(), "w");
    // Enter says it, and the keys are the hero's again.
    shown.click(0, "Say");
    shown.key(KeyCode::Enter);
    assert_eq!(shown.me().entered, 1);
    assert!(moved(&mut shown));
}

#[test]
fn a_pad_writes_from_a_sheet_of_letters() {
    let mut shown = Shown::writing(who, [1280, 720], 1.0);
    shown.game.screen().pad(Pad::DPAD_UP);
    shown.pictures(2);
    shown.pad(PadIntent::Activate);
    // A, then down a row and three along.
    shown.pad(PadIntent::Activate);
    shown.pad(PadIntent::Down);
    for _ in 0..3 {
        shown.pad(PadIntent::Right);
    }
    shown.pad(PadIntent::Activate);
    assert_eq!(shown.me().name.as_str(), "An");
    // The way down goes on through the rows of letters to the words under them.
    for _ in 0..3 {
        shown.pad(PadIntent::Down);
    }
    let on = |shown: &Shown| {
        let interface = shown.game.screen.interface.borrow();
        let mut controls = interface.controls();
        let control = controls.find(|control| Some(control.id) == interface.focus);
        control.map(|control| control.label.clone())
    };
    while on(&shown).as_deref() != Some("Done") {
        let before = on(&shown);
        shown.pad(PadIntent::Right);
        assert_ne!(on(&shown), before, "the sheet ends in Done");
    }
    shown.pad(PadIntent::Activate);
    shown.pictures(1);
    assert_eq!(
        (shown.me().entered, on(&shown).as_deref()),
        (1, Some("Name"))
    );
}

#[test]
fn cancel_puts_the_sheet_of_letters_away_and_a_keyboard_writes_on() {
    let on_field = |shown: &Shown| {
        let interface = shown.game.screen.interface.borrow();
        interface.focus.is_some_and(|id| interface.is_field(id))
    };
    let open = || {
        let mut shown = Shown::writing(who, [1280, 720], 1.0);
        shown.game.screen().pad(Pad::DPAD_UP);
        shown.pictures(2);
        shown.pad(PadIntent::Activate);
        shown.pad(PadIntent::Activate);
        assert!(!on_field(&shown), "a letter has the focus");
        shown
    };
    let mut shown = open();
    shown.pad(PadIntent::Cancel);
    assert!(on_field(&shown));
    assert_eq!(shown.me().name.as_str(), "A", "what was written stays");
    let mut shown = open();
    shown.key(KeyCode::Escape);
    assert!(on_field(&shown));
    let mut shown = open();
    shown.types("da", KeyCode::KeyD);
    assert!(on_field(&shown));
    shown.key(KeyCode::Enter);
    assert_eq!((shown.me().name.as_str(), shown.me().entered), ("Ada", 1));
}

#[test]
fn a_finger_brings_up_the_systems_keyboard_and_the_field_stands_over_it() {
    for (extent, density) in [([2532, 1170], 3.0), ([1170, 2532], 3.0)] {
        let mut shown = Shown::writing(who, extent, density);
        let reader = Reader::default();
        shown.display = shown.display.read_by(&reader);
        let tell = |shown: &mut Shown| {
            shown.pictures(4);
            let interface = shown.game.screen.interface.borrow();
            shown.display.enlarge(&shown.game);
            shown.display.tell(&interface, shown.now);
        };
        let at = Some(shown.middle("Name"));
        for event in [
            Event::Press {
                contact: Contact::Touch(1),
                position: at,
                intent: None,
            },
            Event::Release(Contact::Touch(1), at),
        ] {
            shown.event(event);
            tell(&mut shown);
        }
        tell(&mut shown);
        let spoken = reader.take().expect("the field, for a keyboard");
        assert_eq!(spoken.parts.len(), 1, "nobody listens to the rest");
        let (id, _) = spoken.writing.expect("a field to write in");
        let [_, y, _, high] = spoken.part(id).expect("where it is").bounds;
        // A phone's keyboard has this much of its screen on its side and upright.
        let free = if extent[0] > extent[1] { 0.44 } else { 0.56 };
        assert!(
            y + high <= f64::from(extent[1]) * free,
            "{extent:?}: {y} {high}"
        );
        // Its return key ends the writing, and the keyboard goes.
        shown.event(Event::Text("Bo".to_owned(), TextSource::Typed));
        shown.event(Event::Ask(Ask::Enter(id)));
        tell(&mut shown);
        assert_eq!((shown.me().name.as_str(), shown.me().entered), ("Bo", 1));
        assert_eq!(reader.take().expect("no field").writing, None);
    }
}

fn hear(shown: &mut Shown, reader: &Reader) -> Option<thrum_ui::Spoken> {
    shown.now += std::time::Duration::from_secs(1);
    shown.pictures(2);
    let interface = shown.game.screen.interface.borrow();
    shown.display.tell(&interface, shown.now);
    drop(interface);
    reader.take()
}

/// A hotbar beside what a key does.
fn carried(mut ui: Ui<'_>, _: Screen<'_, String>, _: Screen<'_, Me>) {
    ui.bottom_left(|ui| {
        ui.slot(SpriteAsset::new("items/lantern")).count(1);
        ui.slot(SpriteAsset::new("items/potion")).count(3);
        ui.slot(SpriteAsset::new("items/arrow")).count(0);
        ui.slot(None).called("Empty").count(0);
        ui.bar(0.5).called("Health");
        ui.prompt(Play::BAG).caption("Bag");
    });
}

#[test]
fn a_reader_hears_a_slot_by_what_is_seen_and_what_a_key_does_before_the_key() {
    let mut shown = Shown::writing(carried, [1280, 720], 1.0);
    let reader = Reader::default();
    reader.want(true);
    shown.display = shown.display.read_by(&reader);
    let spoken = hear(&mut shown, &reader).expect("a screen");
    let said = spoken.parts.iter();
    let said: Vec<_> = said
        .map(|part| (part.words.as_str(), part.value.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            ("Lantern", None),
            ("Potion", Some("3")),
            ("Arrow", Some("0")),
            ("Empty", None),
            ("Health", None),
            ("Bag", Some("Tab")),
        ]
    );
}

#[test]
fn a_reader_hears_the_whole_screen_in_order_and_works_it() {
    let mut shown = Shown::writing(who, [1280, 720], 1.0);
    let reader = Reader::default();
    reader.want(true);
    shown.display = shown.display.read_by(&reader);
    let hear = |shown: &mut Shown| hear(shown, &reader);
    let spoken = hear(&mut shown).expect("a screen");
    let said: Vec<_> = spoken
        .parts
        .iter()
        .map(|part| part.words.as_str())
        .collect();
    assert_eq!(
        said,
        ["Who are you?", "Name", "Anchor", "Subtitles", "Begin"]
    );
    assert_eq!(spoken.menu.as_deref(), Some("Who are you?"));
    assert_eq!(spoken.parts[2].role, SpokenRole::Picture);
    assert_eq!(spoken.parts[3].role, SpokenRole::Switch(false));
    assert_eq!(spoken.focus, Some(spoken.parts[1].id));
    assert_eq!(hear(&mut shown), None, "it says each thing once");

    shown.event(Event::Ask(Ask::Press(spoken.parts[3].id)));
    shown.event(Event::Ask(Ask::Write(
        spoken.parts[1].id,
        "Ada".to_owned(),
        1,
    )));
    shown.event(Event::Ask(Ask::Focus(spoken.parts[4].id)));
    let spoken = hear(&mut shown).expect("another screen");
    assert_eq!(spoken.parts[3].role, SpokenRole::Switch(true));
    assert_eq!(spoken.parts[1].value.as_deref(), Some("Ada"));
    assert_eq!(spoken.focus, Some(spoken.parts[4].id));
}
