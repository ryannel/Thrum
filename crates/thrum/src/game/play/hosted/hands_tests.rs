//! A tool's hands on a laid-out interface, a picture at a time as a host shows them, with no GPU.
use serde_json::{Value, json};
use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use super::interface::{Display, hands::Reach};
use crate::{
    Recording, RulesModule, TestGame, frame::ui::Element, game::assets::Assets, prelude::*,
};

const EXTENT: [u32; 2] = [960, 540];

#[derive(Actions)]
struct Drive {
    #[bind(Key::W, Key::Space)]
    push: Button,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape, Pad::START)]
    open: Button,
    #[bind(Key::P)]
    halt: Button,
    #[bind(Key::Space)]
    look: Button,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    None,
    Paused,
    Settings,
}

fn push(_: Inputs<'_, Drive>) {}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
fn hud(mut ui: Ui<'_>, menu: MyInput<'_, Menu>, pause: Pause<'_>, mut page: Screen<'_, Page>) {
    ui.top_left(|ui| ui.text(if pause.is_on() { "halted" } else { "running" }));
    if menu.halt.pressed {
        pause.toggle();
    }
    if menu.open.pressed {
        *page = if *page == Page::None {
            Page::Paused
        } else {
            Page::None
        };
    }
    let shown = *page;
    let (title, button, next) = match shown {
        Page::None => return,
        Page::Paused => ("Paused", "Settings", Page::Settings),
        Page::Settings => ("Settings", "Resume", Page::None),
    };
    ui.modal(title, |ui| {
        if ui.button(button).clicked() {
            *page = next;
        }
        ui.button("Quit");
        ui.button("Quit");
    })
    .pausing();
}

fn describe() -> Game {
    Game::new("Hands")
        .add(RulesModule::declared(
            module_path!(),
            "crate::game::play::hosted::hands_tests",
            Some("hands"),
            None,
            (None, None, "thrum", None),
        ))
        .scene(|scene: &mut Scene| {
            scene.rules(push);
            scene.each_frame(hud);
        })
}

/// A game under a tool's hold, whose pictures are laid out and submitted here.
struct Shown {
    game: TestGame,
    display: Display,
    tool: BufReader<TcpStream>,
    now: Duration,
}

impl Shown {
    fn new() -> Self {
        Self::of(describe())
    }

    fn of(game: Game) -> Self {
        let mut game = game.test().expect("a game");
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let address = listener.local_addr().expect("its address");
        game.__dev_connect(address).expect("a link");
        let (tool, _) = listener.accept().expect("the game");
        game.hosted = true;
        let mut shown = Self {
            display: Display::replay(&game.theme).expect("a display"),
            game,
            tool: BufReader::new(tool),
            now: Duration::ZERO,
        };
        shown.ask(json!({"request": "pause"}));
        shown
    }

    fn frame(&mut self) {
        let (game, now) = (&mut self.game, self.now);
        assert!(game.__dev_pump());
        let display = &mut self.display;
        game.work_hands(&mut Reach { display, now }, now);
        game.keep_tool_hold().expect("the hold");
        assert!(game.publish_screen_page());
        let extent = EXTENT.map(|side| f32::from(u16::try_from(side).expect("a small side")));
        game.draw_sample(0.0, Some(1.0), Some(extent))
            .expect("a picture");
        self.display
            .draw_layout(game, EXTENT, false)
            .expect("a layout");
        game.screen().__picture_submitted();
        if let Some(hands) = game.dev_link.as_mut().and_then(|link| link.hands.as_mut()) {
            hands.picture_shown();
        }
        self.display.submit_layout(game, now);
        self.now += Duration::from_millis(16);
    }

    fn ask(&mut self, mut request: Value) -> Value {
        request["id"] = 1.into();
        let stream = self.tool.get_mut();
        stream
            .write_all(format!("{request}\n").as_bytes())
            .expect("a request");
        let wait = Some(Duration::from_millis(1));
        self.tool
            .get_ref()
            .set_read_timeout(wait)
            .expect("a timeout");
        let mut line = String::new();
        for _ in 0..200 {
            self.frame();
            if self.tool.read_line(&mut line).is_ok_and(|read| read > 0) {
                return serde_json::from_str(&line).expect("a reply");
            }
        }
        panic!("no reply to {request}");
    }

    fn screen(&mut self, mut act: Value) -> Value {
        act["request"] = "screen".into();
        let reply = self.ask(act);
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }

    /// Click the middle of a button, as an agent does that read its place.
    fn click_at(&mut self, label: &str) -> Value {
        let screen = self.screen(json!({}));
        let mut rows = screen["rows"].as_array().expect("rows").iter();
        let row = rows.find(|row| row["button"] == label).expect(label);
        let [x, y, width, height] = [0, 1, 2, 3].map(|part| row["at"][part].as_f64().expect("at"));
        let at = [x + width / 2.0, y + height / 2.0];
        self.screen(json!({"pointer": at, "key": ["MouseLeft"]}))
    }
}

fn words(game: &TestGame) -> Vec<String> {
    let interface = game.screen.interface.borrow();
    let elements = interface.submitted.iter().flat_map(|group| &group.elements);
    let text = |element: &Element| match element {
        Element::Text(text, ..) => Some(text.clone()),
        _ => None,
    };
    elements.filter_map(text).collect()
}

#[test]
fn a_click_by_place_answers_with_the_screen_it_made() {
    let mut shown = Shown::new();
    let menu = shown.screen(json!({"key": ["esc"]}));
    assert_eq!(
        (&menu["modal"], &menu["paused"]),
        (&json!("Paused"), &json!(true))
    );

    let settings = shown.click_at("Settings");
    assert_eq!(settings["modal"], "Settings", "{settings}");
    let pressed = json!([{"press": "pointer", "did": "activated", "on": "Settings"}]);
    assert_eq!(settings["pressed"], pressed);
    let play = shown.click_at("Resume");
    assert_eq!(
        (&play["modal"], &play["paused"]),
        (&Value::Null, &json!(false)),
        "{play}"
    );

    // Two buttons of one name are told apart by their places.
    shown.screen(json!({"key": ["Escape"]}));
    let twice = shown.ask(json!({"request": "screen", "click": "Quit"}));
    assert!(
        twice["error"].as_str().unwrap().contains("`pointer`"),
        "{twice}"
    );
}

#[derive(crate::Settings)]
struct Taste {
    #[slider(0.0..=1.0, default = 0.5, step = 0.1)]
    salt: f32,
    #[toggle(default = true)]
    subtitles: bool,
}

#[test]
fn a_tool_works_the_options_menu_by_its_words() {
    let game = Game::new("Taste").local_options::<Taste>();
    let mut shown = Shown::of(game.scene(|scene: &mut Scene| scene.pause_menu(PauseMenu::new())));
    let row = |screen: &Value, kind: &str, name: &str| {
        let mut rows = screen["rows"].as_array().expect("rows").iter();
        rows.find(|row| row[kind] == name)
            .unwrap_or_else(|| panic!("no {kind} {name} in {screen}"))
            .clone()
    };
    let focused = |screen: &Value| {
        let mut rows = screen["rows"].as_array().expect("rows").iter();
        rows.find(|row| row["focused"] == true)
            .expect("a focus")
            .clone()
    };
    shown.screen(json!({"pad": ["START"]}));
    shown.screen(json!({"pad": ["DPAD_DOWN"]}));
    let options = shown.screen(json!({"pad": ["SOUTH"]}));
    assert_eq!(options["modal"], "Options");
    // The focus is on the page and not on its name, and goes back to where it was.
    assert!(focused(&options)["pages"].is_null(), "{options}");
    let paused = shown.screen(json!({"pad": ["EAST"]}));
    assert_eq!(focused(&paused)["button"], "Options", "{paused}");
    shown.screen(json!({"pad": ["SOUTH"]}));
    let paused = shown.screen(json!({"click": "Back"}));
    assert_eq!(focused(&paused)["button"], "Options", "{paused}");
    shown.screen(json!({"pad": ["SOUTH"]}));
    let page = shown.screen(json!({"click": "Game"}));
    // A page begins at its first row, not at the button that took the vanished row's place.
    assert_eq!(focused(&page)["slider"], "Salt", "{page}");
    assert_eq!(row(&page, "toggle", "Subtitles")["value"], "On");
    let page = shown.screen(json!({"choose": "Salt=80%"}));
    assert_eq!(row(&page, "slider", "Salt")["value"], "80%");
    let page = shown.screen(json!({"choose": "Subtitles=Off"}));
    assert_eq!(row(&page, "toggle", "Subtitles")["value"], "Off");
    let refused = shown.ask(json!({"request": "screen", "choose": "Subtitles=Loud"}));
    assert!(refused["error"].is_string(), "{refused}");
    // By its place, as a finger does.
    let page = shown.click_at("Reset to defaults");
    assert_eq!(row(&page, "slider", "Salt")["value"], "50%");
    let play = shown.screen(json!({"pad": ["START"]}));
    assert_eq!(play["modal"], Value::Null, "{play}");
}

#[test]
fn a_press_that_the_screen_reads_is_not_called_ignored() {
    let mut shown = Shown::new();
    let did = |screen: &Value| screen["pressed"][0]["did"].as_str().unwrap().to_owned();
    shown.screen(json!({"pad": ["START"]}));
    let closed = shown.screen(json!({"pad": ["START"]}));
    assert_eq!(
        (&closed["modal"], did(&closed).as_str()),
        (&Value::Null, "passed_to_game")
    );

    let push = shown.screen(json!({"key": ["W"]}));
    assert_eq!(did(&push), "sampled", "{push}");
    let halted = shown.screen(json!({"key": ["P"]}));
    assert_eq!(
        (&halted["paused"], did(&halted).as_str()),
        (&json!(true), "passed_to_game")
    );
    // Only play reads W, and the screen reads Space too.
    let push = shown.screen(json!({"key": ["W"]}));
    assert_eq!(did(&push), "paused_screen_ignores_new_press");
    assert_eq!(
        did(&shown.screen(json!({"key": ["Space"]}))),
        "passed_to_game"
    );
    let running = shown.screen(json!({"key": ["P"]}));
    assert_eq!(
        (&running["paused"], did(&running).as_str()),
        (&json!(false), "passed_to_game")
    );
}

#[test]
fn a_trace_draws_the_screen_that_the_tool_held() {
    let mut shown = Shown::new();
    shown.screen(json!({"ticks": 3}));
    let running = shown.game.committed_tick();
    let shows = |shown: &mut Shown, tick: u64, word: &str| {
        let text = shown
            .game
            .recording_fragment(tick, 0, None)
            .expect("a recording");
        let run = Recording::from_bytes(text["fragment"].as_str().unwrap().as_bytes());
        let mut replay = describe()
            .open_recording(run.expect("a run"))
            .expect("a replay");
        replay.park_trace(Assets::default());
        replay
            .prepare_trace(1, tick, None, EXTENT, false)
            .expect("a trace");
        assert_eq!(words(&replay), [word], "before tick {tick}");
        let report = replay.commit_trace().expect("a report");
        assert_eq!(words(&replay), [word], "after tick {tick}");
        assert_eq!(
            report["routing"]["pause"],
            Value::Null,
            "the tool's own switch"
        );
    };
    assert_eq!(words(&shown.game), ["running"]);
    shows(&mut shown, running, "running");

    // Pressing a key that turns the game's own pause on does so in the trace too.
    shown.game.dev_entry = Some(describe);
    let press = |shown: &Shown, tick| shown.game.inspect_input(tick, Some("key:P"), EXTENT);
    let report = press(&shown, running).expect("a report");
    assert_eq!(report["routing"]["pause"], json!(["switch on by player 0"]));
    assert!(
        report["screen"]["changes"].to_string().contains("halted"),
        "{report}"
    );

    let mark = shown.ask(json!({"request": "mark"}))["result"]["mark"].clone();
    shown.screen(json!({"key": ["P"]}));
    shown.ask(json!({"request": "step", "ticks": 2}));
    assert_eq!(words(&shown.game), ["halted"]);
    let halted = shown.game.committed_tick();
    shows(&mut shown, halted, "halted");
    let report = press(&shown, halted).expect("a report");
    assert_eq!(
        report["routing"]["pause"],
        json!(["switch off by player 0"])
    );

    // Going back to a mark goes back to the game's own pause there.
    shown.ask(json!({"request": "rewind", "mark": mark}));
    shown.frame();
    assert_eq!(words(&shown.game), ["running"]);
}
