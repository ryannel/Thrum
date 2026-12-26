use serde_json::{Value, json};
use thrum_test_support::Scratch;

use super::{Sources, Spot, Thing};
use crate::fs;

const RULES: &str = r#"use thrum::prelude::*;

#[derive(Settings)]
pub struct Feel {
    /// Metres a second.
    #[slider(1.0..=6.0, default = 5.0, label = "Speed")]
    pub speed: Num,
    #[slider(4..=14, default = JUMP)]
    pub jump: Num,
    #[toggle]
    pub assist: bool,
    #[choice(label = "Pace", default = Pace::Slow)]
    pub pace: Pace,
    #[slider(0.0..=9.0, default = 2.0 * 1.5)]
    pub worked: Num,
}

#[derive(Data)]
pub enum Pace { Slow, Fast }

const JUMP: Num = num(8.0);
const WARM: Color = Color::hex(0xff_8a_1f);
pub const EMBERS: [[f32; 3]; 3] = [
    [3.2, 3.4, -1.6],
    [-8.0, 2.5, 1.5], // over the garden
    [9.6, 2.5, -0.2],
];
const START: Vec3 = Vec3::lit(0.0, 0.6, 10.6);

prefabs! {
    const GUARD: Prefab = "guard";
}

fn prefabs(game: Game) -> Game {
    game.prefab(GUARD, (Health { points: 100 }, Shape2d::circle(0.12)))
}

fn scatter(mut entities: Entities) {
    for [x, y, z] in EMBERS {
        let ember = Model::sphere(0.22);
        entities.spawn((Transform3d::at(x, y, z), ember, Ember));
    }
    let lamp = Light3d::cone(WARM, 12, Angle::degrees(140)).lumens(5_000);
    entities.spawn((
        Transform3d::at(4, 5, -6).facing(vec3(0, -1, 0)),
        lamp,
    ));
    entities.spawn((Transform3d::at(1, 1, -2), Light3d::glow(8), Mine { depth: 2.5, at: vec3(1, 2, 3) }));
    entities.spawn(GUARD.at(4.0, num(2.0) * 3).with(Health { points: 51 }));
    entities.spawn(GUARD.at_point(START));
    entities.spawn(torch());
}

fn torch() -> impl Spawn {
    (Transform3d::from(START), Light3d::point(Color::GOLD, 4.5))
}
"#;

const SCREEN: &str = r"use thrum::prelude::*;

const SUN: f32 = 16.0;

fn island(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(SUN, 118.0));
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Walk::LOOK)
            .distance(7.5),
    );
}

fn night(scene: &mut Scene) {
    scene.sky(Sky { moon: 0.2, ..Sky::night() });
}

fn game() -> Game {
    Game::new(NAME).look(Look::standard())
}
";

fn game() -> (Scratch, Sources) {
    let root = Scratch::new("written");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/rules.rs"), RULES).unwrap();
    fs::write(root.join("src/screen.rs"), SCREEN).unwrap();
    let sources = Sources::read(root.path()).unwrap();
    (root, sources)
}

/// The line of the first text like this, which has something before it.
fn line(text: &str, like: &str) -> usize {
    text[..text.find(like).unwrap()].lines().count()
}

fn made(like: &str) -> Thing {
    let made = ("src/rules.rs".to_owned(), line(RULES, like));
    Thing {
        made: Some(made),
        of_line: 1,
        ..Thing::default()
    }
}

/// The line that a value was on, as it is once the value is kept.
fn kept(root: &Scratch, sources: &Sources, spot: &Spot, to: &Value) -> String {
    let before = fs::read_to_string(root.join(&spot.file)).unwrap();
    sources.put(spot, &spot.write(to).unwrap()).unwrap();
    let after = fs::read_to_string(root.join(&spot.file)).unwrap();
    let changed: Vec<_> = after
        .lines()
        .filter(|line| !before.lines().any(|old| old == *line))
        .collect();
    fs::write(root.join(&spot.file), before).unwrap();
    changed.join("\n").trim().to_owned()
}

#[test]
fn a_setting_is_kept_in_its_own_line_and_style() {
    let (root, sources) = game();
    let none = json!({});
    let keep = |key: &str, control: &Value, to: Value| {
        let spot = sources.setting(key, control).unwrap();
        (kept(&root, &sources, &spot, &to), spot.also)
    };
    assert_eq!(
        keep("feel.speed", &none, json!(3.5)),
        (
            r#"#[slider(1.0..=6.0, default = 3.5, label = "Speed")]"#.into(),
            None
        )
    );
    // Through the constant that it names, which nothing else reads.
    assert_eq!(
        keep("feel.jump", &none, json!(9)),
        ("const JUMP: Num = num(9.0);".into(), None)
    );
    assert_eq!(
        keep("feel.assist", &none, json!(true)).0,
        "#[toggle(default = true)]"
    );
    let pace = json!({"choices": ["Slow", "Really fast"]});
    let fast = r#"#[choice(label = "Pace", default = Pace::Fast)]"#;
    assert_eq!(keep("feel.pace", &pace, json!("Really fast")).0, fast);
    let why = sources.setting("feel.worked", &none).unwrap_err();
    assert_eq!(why, "src/rules.rs:14 works it out: 2.0 * 1.5");
    assert!(
        sources
            .setting("sound.volume", &none)
            .unwrap_err()
            .contains("no struct")
    );
}

#[test]
fn a_component_is_kept_where_its_entity_was_made() {
    let (root, sources) = game();
    let keep = |thing: &Thing, component: &str, field: &str, held: Value, to: Value| {
        let field: Vec<_> = field.split('.').map(str::to_owned).collect();
        let spot = sources.component(thing, component, &field, &held)?;
        Ok::<_, String>((kept(&root, &sources, &spot, &to), spot.also))
    };
    let at = |x: f64, y: f64, z: f64| json!({"position": {"x": x, "y": y, "z": z}});
    // One row of the table that the loop went over, and not the one that says the same height.
    let ember = Thing {
        of_line: 3,
        ..made("entities.spawn((Transform3d::at(x")
    };
    let (row, also) = keep(
        &ember,
        "Transform3d",
        "position.y",
        at(9.6001, 2.5, -0.2),
        json!(3),
    )
    .unwrap();
    assert_eq!((row.as_str(), also), ("[9.6, 3.0, -0.2],", None));
    let why = keep(
        &ember,
        "Transform3d",
        "position.y",
        at(0.0, 2.5, 0.0),
        json!(3),
    )
    .unwrap_err();
    assert!(why.contains("loop over EMBERS"), "{why}");

    let lamp = made("entities.spawn((\n");
    let place = |x: f64| at(x, 5.0, -6.0);
    assert_eq!(
        keep(&lamp, "Transform3d", "position.x", place(4.0), json!(4.25))
            .unwrap()
            .0,
        "Transform3d::at(4.25, 5, -6).facing(vec3(0, -1, 0)),"
    );
    let (moved, also) = keep(&lamp, "Transform3d", "position.x", place(6.0), json!(7)).unwrap();
    assert!(moved.contains("at(7, 5, -6)") && also.unwrap().contains("the source says 4"));
    let light = json!({"color": [1.0, 0.25, 0.01, 1.0], "lumens": 5000.0, "reach": 12.0});
    assert!(
        keep(&lamp, "Light3d", "lumens", light.clone(), json!(1200))
            .unwrap()
            .0
            .ends_with(".lumens(1_200);")
    );
    assert_eq!(
        keep(&lamp, "Light3d", "color.2", light, json!(1))
            .unwrap()
            .0,
        "const WARM: Color = Color::hex(0xff_8a_ff);"
    );

    let mine = made("entities.spawn((Transform3d::at(1, 1");
    let glow = json!({"lumens": 800.0, "reach": 8.0});
    assert!(
        keep(&mine, "Light3d", "reach", glow.clone(), json!(9))
            .unwrap()
            .0
            .contains("Light3d::glow(9)")
    );
    assert!(
        keep(&mine, "Light3d", "lumens", glow, json!(300))
            .unwrap()
            .0
            .contains("Light3d::glow(8).lumens(300),")
    );
    let depth = json!({"depth": 2.5, "at": {"x": 1.0, "y": 2.0, "z": 3.0}});
    assert!(
        keep(&mine, "Mine", "depth", depth.clone(), json!(3))
            .unwrap()
            .0
            .contains("depth: 3.0,")
    );
    assert!(
        keep(&mine, "Mine", "at.y", depth, json!(5))
            .unwrap()
            .0
            .contains("vec3(1, 5, 3)")
    );

    let guard = Thing {
        prefab: Some("guard".into()),
        of_prefab: 2,
        ..made("entities.spawn(GUARD.at(")
    };
    let health = |points: u32| json!({"points": points});
    assert!(
        keep(&guard, "Health", "points", health(51), json!(80))
            .unwrap()
            .0
            .contains("points: 80")
    );
    let place = json!({"position": {"x": 4.0, "y": 6.0}});
    let why = keep(&guard, "Transform2d", "position.y", place, json!(7)).unwrap_err();
    assert!(why.ends_with("works it out: num(2.0) * 3"), "{why}");
    // What only the prefab says is everybody's.
    let other = Thing {
        prefab: Some("guard".into()),
        of_prefab: 2,
        ..made("entities.spawn(GUARD.at_point")
    };
    let (line, also) = keep(&other, "Health", "points", health(100), json!(90)).unwrap();
    assert!(
        line.contains("points: 90") && also.unwrap().contains("1 others are of the same prefab")
    );
    let points = sources
        .component(&other, "Health", &["points".to_owned()], &health(100))
        .unwrap();
    assert!(
        points
            .write(&json!(9.5))
            .unwrap_err()
            .contains("a whole number")
    );
    let torch = made("entities.spawn(torch");
    let gold = json!({"color": [1.0, 0.584, 0.078, 1.0], "lumens": 800.0, "reach": 4.5});
    assert!(
        keep(&torch, "Light3d", "color.1", gold, json!(0.25))
            .unwrap()
            .0
            .contains("Color::rgb(1.0, 0.25, 0.078)")
    );
}

#[test]
fn a_scenes_sky_and_camera_are_kept_and_what_nobody_wrote_gets_a_call() {
    let (root, sources) = game();
    let keep = |key: &str, like: &str, held: Value, to: f64| {
        let made = Some(("src/screen.rs".to_owned(), line(SCREEN, like)));
        let spot = sources.scene(key, made, &held)?;
        Ok::<_, String>((kept(&root, &sources, &spot, &json!(to)), spot.also))
    };
    let sky = json!({"sun_height": 16.0, "sun_bearing": 118.0, "haze": 0.15, "moon": 0.2});
    assert_eq!(
        keep("sky.sun_height", "scene.sky(", sky.clone(), 20.0)
            .unwrap()
            .0,
        "const SUN: f32 = 20.0;"
    );
    assert!(
        keep("sky.sun_bearing", "scene.sky(", sky.clone(), 90.0)
            .unwrap()
            .0
            .contains("sun(SUN, 90.0)")
    );
    let hazy = "scene.sky(Sky::clear().sun(SUN, 118.0).haze(0.3));";
    assert_eq!(
        keep("sky.haze", "scene.sky(", sky.clone(), 0.3).unwrap().0,
        hazy
    );
    let night = "scene.sky(Sky { moon";
    assert!(
        keep("sky.moon", night, sky.clone(), 0.0)
            .unwrap()
            .0
            .contains("moon: 0.0,")
    );
    let sun = keep("sky.sun_height", night, sky, -12.0).unwrap().0;
    assert_eq!(
        sun,
        "scene.sky(Sky { moon: 0.2, ..Sky::night().sun(-12.0, 118.0) });"
    );
    let camera = json!({"distance": 7.5, "fov": 35.0});
    assert_eq!(
        keep("camera.distance", "scene.camera(", camera.clone(), 9.0)
            .unwrap()
            .0,
        ".distance(9.0),"
    );
    let wide = keep("camera.fov", "scene.camera(", camera, 50.0).unwrap().0;
    assert_eq!(wide, ".distance(7.5)\n            .fov(50.0),");
    let look = json!({"exposure": 0.0});
    let made = "Game::new(NAME).look(Look::standard().exposure(-0.5))";
    assert_eq!(
        keep("look.exposure", "Game::new(", look, -0.5).unwrap().0,
        made
    );
}

#[test]
fn a_file_that_was_saved_meanwhile_is_left_alone() {
    let (root, sources) = game();
    let spot = sources.setting("feel.speed", &json!({})).unwrap();
    let edited = RULES.replace("default = 5.0", "default = 2.0");
    fs::write(root.join("src/rules.rs"), &edited).unwrap();
    assert!(sources.put(&spot, "3.0").is_err());
    assert_eq!(
        fs::read_to_string(root.join("src/rules.rs")).unwrap(),
        edited
    );
}

const YARD: &str = r#"use thrum::prelude::*;

const PERCH: i32 = 2;
const DEEP: u32 = 3;
const JUMP: i32 = 8;
const ROWS: usize = 3;
const POSTS: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
const FLOOR: [Num; ROWS] = [num(0.0); ROWS];

#[derive(Settings)]
struct Feel {
    #[slider(4..=14, default = JUMP)]
    jump: Num,
}

impl Mover {
    fn new(speed: impl Into<Num>, reach: Num) -> Self {
        Self { speed: speed.into(), reach, turn: num(4.0), lift: reach * 2 }
    }
    fn quick(speed: i32) -> Self {
        Self::new(speed, num(1.0))
    }
}
impl Health {
    fn full(points: u32) -> Self {
        Self { points, most: points }
    }
}

fn lantern() -> Light3d {
    Light3d::point(FIRE, 5).lumens(700)
}
fn ember() -> Light3d {
    Light3d::glow(3)
}

fn yard(mut entities: Entities) {
    entities.spawn((Transform3d::at(1.6, PERCH, 7.2), lantern(), Mover { depth: num(2) }));
    entities.spawn((Transform3d::at(0, 0, DEEP), lantern(), Named { text: "Ann" }));
    let high = 2.0;
    entities.spawn((Transform3d::at(1, high, 0), Mover::new(num(4.0), num(9.0)), ember()));
    entities.spawn((Transform3d::at(2, high, 0), Health::full(100), Shape2d::circle(0.5)));
    let low: i32 = 1;
    entities.spawn((Transform3d::at(3, low, 0), Mover::quick(4), Grid { rows: ROWS }, ember()));
    let once = 6;
    entities.spawn(Transform3d::at(5, once, 0));
    for [x, y, z] in POSTS {
        entities.spawn(Transform3d::at(x, y, z));
    }
}
"#;

/// What the line of the yard that has this in it becomes when a field is kept, and what is said before.
fn yard(like: &str, of: &str, held: Value, to: Value) -> Result<(String, Option<String>), String> {
    let [held, to] = &[held, to];
    let root = Scratch::new("yard");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/rules.rs"), YARD).unwrap();
    let sources = Sources::read(root.path()).unwrap();
    let (component, field) = of.split_once('.').unwrap();
    let field: Vec<_> = field.split('.').map(str::to_owned).collect();
    let made = YARD[..YARD.find(like).unwrap()].lines().count();
    let thing = Thing {
        made: Some(("src/rules.rs".into(), made)),
        of_line: 1,
        ..Thing::default()
    };
    let spot = sources.component(&thing, component, &field, held)?;
    spot.write(to)?;
    Ok((kept(&root, &sources, &spot, to), spot.also))
}

fn at(x: f64, y: f64, z: f64) -> Value {
    json!({"position": {"x": x, "y": y, "z": z}})
}

#[test]
fn a_whole_number_stays_one_where_its_type_wants_it() {
    let refused = |like: &str, of: &str, held: Value, to: Value| {
        let why = yard(like, of, held, to).unwrap_err();
        assert!(why.contains("the source has a"), "{why}");
    };
    let perch = "at(1.6, PERCH";
    refused(
        perch,
        "Transform3d.position.y",
        at(1.6, 2.0, 7.2),
        json!(2.5),
    );
    let three = yard(perch, "Transform3d.position.y", at(1.6, 2.0, 7.2), json!(3));
    assert_eq!(three, Ok(("const PERCH: i32 = 3;".into(), None)));
    refused(
        "at(0, 0, DEEP",
        "Transform3d.position.z",
        at(0.0, 0.0, 3.0),
        json!(-1),
    );
    refused(
        "at(3, low",
        "Transform3d.position.y",
        at(3.0, 1.0, 0.0),
        json!(1.5),
    );
    refused(
        "at(x, y",
        "Transform3d.position.y",
        at(4.0, 5.0, 6.0),
        json!(5.5),
    );
    // What is only handed to the SDK is converted there.
    let once = yard(
        "at(5, once",
        "Transform3d.position.y",
        at(5.0, 6.0, 0.0),
        json!(6.5),
    );
    assert_eq!(once, Ok(("let once = 6.5;".into(), None)));
    let depth = yard(perch, "Mover.depth", json!({"depth": 2.0}), json!(2.5)).unwrap();
    assert!(depth.0.contains("depth: num(2.5)"));
    // The list would have one more than its three.
    let rows = yard("at(3, low", "Grid.rows", json!({"rows": 3}), json!(4)).unwrap_err();
    assert!(
        rows.contains("ROWS, which is the length of a list"),
        "{rows}"
    );

    let root = Scratch::new("yard");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/rules.rs"), YARD).unwrap();
    let sources = Sources::read(root.path()).unwrap();
    let jump = sources.setting("feel.jump", &json!({})).unwrap();
    assert!(jump.write(&json!(8.5)).is_err());
    assert_eq!(jump.write(&json!(9)).unwrap(), "9");
}

#[test]
fn whatever_gives_two_things_their_number_says_so_first() {
    let lamp = json!({"lumens": 700.0, "reach": 5.0});
    let (line, also) = yard("at(1.6, PERCH", "Light3d.lumens", lamp, json!(5000)).unwrap();
    assert_eq!(line, "Light3d::point(FIRE, 5).lumens(5000)");
    assert_eq!(
        also.unwrap(),
        "lantern is used in 2 places, which all change with it"
    );
    // A call that nobody wrote yet is everybody's as well.
    let ember = json!({"lumens": 800.0, "reach": 3.0});
    let (line, also) = yard("at(1, high", "Light3d.lumens", ember, json!(90)).unwrap();
    assert_eq!(line, "Light3d::glow(3).lumens(90)");
    assert!(also.unwrap().starts_with("ember is used in 2 places"));
    let high = yard(
        "at(1, high",
        "Transform3d.position.y",
        at(1.0, 2.0, 0.0),
        json!(3),
    );
    let (line, also) = high.unwrap();
    assert_eq!(line, "let high = 3.0;");
    assert!(also.unwrap().starts_with("high is used in 2 places"));
}

#[test]
fn a_constructor_is_read_and_not_guessed_at() {
    let mover = || json!({"speed": 4.0, "reach": 9.0, "turn": 4.0, "lift": 18.0});
    let new = |field: &str, to: Value| yard("at(1, high", field, mover(), to);
    let (line, also) = new("Mover.speed", json!(1)).unwrap();
    assert!(
        line.contains("Mover::new(num(1.0), num(9.0))") && also.is_none(),
        "{also:?}"
    );
    let (line, also) = new("Mover.turn", json!(1)).unwrap();
    assert!(line.contains("turn: num(1.0)"), "{line}");
    assert_eq!(
        also.unwrap(),
        "Mover::new is used in 2 places, which all change with it"
    );
    assert!(
        new("Mover.reach", json!(5))
            .unwrap()
            .1
            .unwrap()
            .starts_with("reach of Mover::new is used in 2")
    );
    assert!(
        new("Mover.lift", json!(5))
            .unwrap_err()
            .ends_with("works it out: reach * 2")
    );

    let quick = json!({"speed": 4.0, "reach": 1.0, "turn": 4.0});
    let (line, also) = yard("at(3, low", "Mover.speed", quick.clone(), json!(5)).unwrap();
    assert!(
        line.contains("Mover::quick(5)") && also.is_none(),
        "{line} {also:?}"
    );
    assert!(yard("at(3, low", "Mover.speed", quick, json!(5.5)).is_err());

    let health = json!({"points": 100, "most": 100});
    let (line, also) = yard("at(2, high", "Health.points", health, json!(40)).unwrap();
    assert!(line.contains("Health::full(40)"));
    assert_eq!(
        also.unwrap(),
        "points of Health::full is used in 2 places, which all change with it"
    );
    let text = yard(
        "at(0, 0, DEEP",
        "Named.text",
        json!({"text": "Ann"}),
        json!("Bea"),
    );
    assert_eq!(
        text.unwrap_err(),
        "src/rules.rs:39 says \"Ann\", and Keep writes no text"
    );
    // One that is not the maker's is a guess, and says so.
    let circle = json!({"radius": 0.5});
    let (line, also) = yard("at(2, high", "Shape2d.radius", circle, json!(1)).unwrap();
    assert!(line.contains("circle(1.0)") && also.unwrap().contains("only taken for its radius"));
}

#[test]
fn a_list_that_is_asked_for_again_reads_no_source_again() {
    let (_root, sources) = game();
    // Every text that is read as Rust on this thread has its place after the one before.
    let end = || {
        let token: proc_macro2::TokenStream = "x".parse().unwrap();
        let said = format!("{:?}", token.into_iter().next().unwrap().span());
        let digits: String = said.chars().skip_while(|c| !c.is_ascii_digit()).collect();
        let first = digits.split("..").next().unwrap();
        first.parse::<usize>().unwrap()
    };
    let before = end();
    let lamp = made("entities.spawn((\n");
    let light = json!({"color": [1.0, 0.25, 0.01, 1.0], "lumens": 5000.0});
    for _ in 0..20 {
        let _jump = sources.setting("feel.jump", &json!({})).unwrap();
        let field = ["color".to_owned(), "2".to_owned()];
        let _warm = sources.component(&lamp, "Light3d", &field, &light).unwrap();
    }
    assert!(end() - before < 4, "only the mark itself was read");
}

#[test]
fn the_mark_before_a_text_moves_no_place() {
    let (root, _) = game();
    let path = root.join("src/rules.rs");
    fs::write(&path, format!("\u{feff}{RULES}")).unwrap();
    let sources = Sources::read(root.path()).unwrap();
    let spot = sources.setting("feel.speed", &json!({})).unwrap();
    sources.put(&spot, "3.5").unwrap();
    let wanted = RULES.replace("default = 5.0", "default = 3.5");
    let after = fs::read_to_string(&path).unwrap();
    assert_eq!(after.strip_prefix('\u{feff}'), Some(&*wanted));
}
