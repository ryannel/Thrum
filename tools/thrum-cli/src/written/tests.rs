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
            .contains("whole numbers")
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
