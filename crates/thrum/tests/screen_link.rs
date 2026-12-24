//! A tool plays a game as its player does, over the dev link and with no window: from the title,
//! through a pause and its settings, to the results and "Play again".
#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use serde_json::{Value, json};
use thrum::prelude::*;

use super::frame_costs::Link;

/// Ticks of pushing that win.
const FINISH: u32 = 30;

#[derive(Scene, Default)]
struct Title;

#[derive(Scene)]
struct Hill;

#[derive(Scene)]
struct Results {
    ticks: u32,
}

#[derive(Component)]
struct Ball {
    pushed: u32,
}

#[derive(Resource, Default)]
struct Clock(u32);

#[derive(Actions)]
struct Drive {
    #[bind(Key::W, Pad::SOUTH)]
    push: Button,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Enter)]
    begin: Button,
    #[bind(Key::Escape, Pad::START)]
    pause: Button,
}

/// Which page of the pause menu is open.
#[derive(Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    None,
    Pause,
    Settings,
}

fn title(mut ui: Ui<'_>, keys: MyInput<'_, Menu>, mut request: Request<'_>) {
    ui.center(|ui| {
        ui.title("Marble");
        ui.prompt(Menu::BEGIN).caption("Begin");
    });
    if keys.begin.pressed {
        request.scene(Hill);
    }
}

fn hill(
    mut ui: Ui<'_>,
    keys: MyInput<'_, Menu>,
    clock: Res<'_, Clock>,
    mut page: Screen<'_, Page>,
    mut request: Request<'_>,
) {
    ui.top_left(|ui| {
        ui.status(format!("{} ticks", clock.0));
        ui.button("Give up");
    });
    if keys.pause.pressed {
        *page = if *page == Page::None {
            Page::Pause
        } else {
            Page::None
        };
    }
    match *page {
        Page::None => {}
        Page::Pause => ui
            .modal("Paused", |ui| {
                if ui.button("Resume").clicked() {
                    *page = Page::None;
                }
                if ui.button("Settings").clicked() {
                    *page = Page::Settings;
                }
                let _load = ui.button("Load").enabled(false);
                if ui.button("Start over").clicked() {
                    *page = Page::None;
                    request.scene(Hill);
                }
            })
            .pausing(),
        Page::Settings => ui
            .modal("Settings", |ui| {
                for steps in ["low", "high"] {
                    if ui.card(steps, "How much is drawn").key(steps).chosen() {
                        *page = Page::Pause;
                    }
                }
            })
            .pausing(),
    }
}

fn results(mut ui: Ui<'_>, result: Res<'_, Results>, mut request: Request<'_>) {
    ui.modal("Home", |ui| {
        ui.text(format!("{} ticks", result.ticks));
        if ui.button("Play again").clicked() {
            request.scene(Hill);
        }
    });
}

fn push(ball: &mut Ball, drive: &Drive) {
    ball.pushed += u32::from(drive.push.held);
}

fn run(balls: Query<'_, &Ball>, mut clock: ResMut<'_, Clock>, mut scenes: Scenes<'_>) {
    clock.0 += 1;
    if balls.iter().any(|ball| ball.pushed >= FINISH) {
        scenes.go_to(Results { ticks: clock.0 });
    }
}

fn marble() -> Link {
    let game = Game::new("Marble")
        .scene(|scene: &mut Scene<Title>| {
            scene.accepts::<Hill>();
            scene.each_frame(title);
        })
        .scene(|scene: &mut Scene<Hill>| {
            scene.accepts::<Hill>();
            scene.resource(Clock::default());
            scene
                .players()
                .spawn(|| (Ball { pushed: 0 },))
                .control(push);
            scene.rules(run);
            scene.each_frame(hill);
        })
        .scene(|scene: &mut Scene<Results>| {
            scene.accepts::<Hill>();
            scene.each_frame(results);
        })
        .test()
        .expect("the game starts");
    let mut link = Link::to(game);
    link.request(json!({"request": "pause"}));
    link
}

fn screen(link: &mut Link, mut act: Value) -> Value {
    act["request"] = "screen".into();
    let reply = link.request(act);
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].clone()
}

/// The words of every row, in order.
fn words(screen: &Value) -> Vec<&str> {
    let rows = screen["rows"].as_array().expect("rows").iter();
    let kinds = ["title", "text", "button", "card", "prompt"];
    rows.filter_map(|row| kinds.iter().find_map(|kind| row[kind].as_str()))
        .collect()
}

#[test]
fn a_tool_plays_from_the_title_to_play_again() {
    let mut link = marble();
    let title = screen(&mut link, json!({}));
    assert_eq!(words(&title), ["Marble", "Enter"], "{title}");
    assert_eq!(title["rows"][1]["caption"], "Begin");
    assert_eq!(title["paused"], false, "the tool's hold is not the game's");

    let hill = screen(&mut link, json!({"key": ["Enter"]}));
    assert!(
        hill["scene"]["name"].as_str().unwrap().contains("Hill"),
        "{hill}"
    );
    assert_eq!(
        link.request(json!({"request": "status"}))["result"]["paused"],
        true
    );

    // Play passes only while the tool lets it, and a held key is held all along.
    let before = link.game.resource::<Clock>().unwrap().0;
    screen(&mut link, json!({"key": ["w"], "ticks": 10}));
    assert_eq!(link.game.resource::<Clock>().unwrap().0, before + 10);
    let ball = link.game.find::<With<Ball>>()[0];
    assert_eq!(link.game.get::<Ball>(ball).unwrap().pushed, 10);

    // The game's own pause stops play, though ticks pass for its player.
    let paused = screen(&mut link, json!({"pad": ["START"]}));
    assert_eq!(
        (&paused["modal"], &paused["paused"]),
        (&json!("Paused"), &json!(true))
    );
    let stood = link.game.resource::<Clock>().unwrap().0;
    let still = screen(&mut link, json!({"key": ["W"], "ticks": 20}));
    assert_eq!(still["ticks"], 0, "{still}");
    assert_eq!(link.game.resource::<Clock>().unwrap().0, stood);

    let settings = screen(&mut link, json!({"click": "Settings"}));
    assert_eq!(settings["modal"], "Settings");
    let card = settings["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == "high");
    assert_eq!(card.unwrap()["detail"], "How much is drawn");
    let back = screen(&mut link, json!({"choose": "high"}));
    assert_eq!(back["modal"], "Paused");
    let play = screen(&mut link, json!({"click": "Resume"}));
    assert_eq!(
        (&play["modal"], &play["paused"]),
        (&Value::Null, &json!(false))
    );

    let home = screen(&mut link, json!({"pad": ["south"], "ticks": 25}));
    assert_eq!(home["modal"], "Home", "{home}");
    let again = screen(&mut link, json!({"click": "Play again"}));
    assert!(
        again["scene"]["name"].as_str().unwrap().contains("Hill"),
        "{again}"
    );
    let clock = link.game.resource::<Clock>().unwrap().0;
    assert!(clock < 5, "a new run began at {clock}");
}

#[test]
fn a_press_that_cannot_land_says_why() {
    let mut link = marble();
    screen(&mut link, json!({"key": ["Enter"]}));
    let why = |link: &mut Link, act: Value| {
        let mut act = act;
        act["request"] = "screen".into();
        let reply = link.request(act);
        reply["error"].as_str().expect("a refusal").to_owned()
    };
    let none = why(&mut link, json!({"click": "Resume"}));
    assert!(
        none.contains("no control by that name") && none.contains("Give up"),
        "{none}"
    );
    screen(&mut link, json!({"key": ["Escape"]}));
    assert!(why(&mut link, json!({"click": "Load"})).contains("disabled"));
    assert!(why(&mut link, json!({"click": "Give up"})).contains("blocked by the modal"));
    assert!(why(&mut link, json!({"key": ["Copy"]})).contains("no key by that name"));
    assert!(why(&mut link, json!({"pad": ["A"]})).contains("SOUTH"));
    assert!(why(&mut link, json!({"key": ["W"], "ticks": 121})).contains("120"));
}

#[test]
fn the_tools_hold_outlasts_a_scene_and_a_games_own_pause() {
    let mut link = marble();
    let paused =
        |link: &mut Link| link.request(json!({"request": "status"}))["result"]["paused"] == true;
    screen(&mut link, json!({"key": ["Enter"]}));
    screen(&mut link, json!({"key": ["Escape"]}));
    // Starting over ends the menu's pause, and not the tool's.
    screen(&mut link, json!({"click": "Start over"}));
    assert!(paused(&mut link));
    let clock = link.game.resource::<Clock>().unwrap().0;
    link.game.step_ticks(5).unwrap();
    assert_eq!(link.game.resource::<Clock>().unwrap().0, clock);
    // Let go, the game runs.
    link.request(json!({"request": "resume"}));
    link.game.step_ticks(5).unwrap();
    assert!(!paused(&mut link));
    assert!(link.game.resource::<Clock>().unwrap().0 > clock);
}

#[test]
fn a_trigger_is_pulled_part_of_the_way() {
    #[derive(Actions)]
    struct Pedals {
        #[bind(Key::W, Pad::RIGHT_TRIGGER)]
        gas: Pull,
        #[bind(Pad::LEFT_STICK_X)]
        steer: Axis,
    }
    #[derive(Component, Default)]
    struct Kart {
        went: Num,
        turned: Num,
    }
    fn road(scene: &mut Scene) {
        scene.players().spawn(|| (Kart::default(),)).control(go);
    }
    fn go(kart: &mut Kart, pedals: &Pedals) {
        kart.went += *pedals.gas;
        kart.turned += *pedals.steer;
    }
    let mut link = Link::to(Game::new("Kart").scene(road).test().expect("a game"));
    let kart = link.game.find::<With<Kart>>()[0];
    screen(
        &mut link,
        json!({"triggers": [0, 0.5], "left_stick": [-1, 0], "ticks": 10}),
    );
    let Kart { went, turned } = link.game.get(kart).expect("the kart");
    assert!(
        (went - 5).abs() < 0.1 && turned == -10,
        "{went:?} {turned:?}"
    );
}
