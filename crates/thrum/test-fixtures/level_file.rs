//! A game whose level is a file: what comes in, what a save changes, and what is refused.

use thrum::{Link, RulesModule, TestGame, TestMatch, prelude::*};
use thrum_scenery::{
    By, Kind, Lamp, Level, LevelModel, Place, Scenery, Solids, Surface, Thing, Value, Wish,
};

const YARD: LevelAsset = LevelAsset::new("yard");
const WALLS: Layer = Layer::new("walls");
const GROUND: Layer = Layer::new("ground");
const START: Mark = Mark::new("Start");

prefabs! {
    const CHEST: Prefab = "chest";
    const GUARD: Prefab = "guard";
}

#[derive(Component)]
struct Chest {
    gold: u32,
    open: bool,
}

#[derive(Component)]
struct Guard {
    courage: Num,
}

fn thing(name: &str, at: [f32; 3], kind: Kind) -> Thing {
    Thing {
        name: name.to_owned(),
        place: Place {
            at,
            ..Place::default()
        },
        under: Vec::new(),
        kind,
        values: Vec::new(),
    }
}

fn valued(mut thing: Thing, values: &[(&str, Value)]) -> Thing {
    let values = values.iter();
    thing.values = values
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    thing
}

const BLOCK: Kind = Kind::Model {
    model: 0,
    solid: Wish::AsItLooks,
};

/// A table of one shape, a triangle that faces up.
fn told(things: Vec<Thing>) {
    let scenery = Scenery {
        models: vec![Solids {
            model: "yard#Block".to_owned(),
            surface: Some(Surface {
                corners: vec![[0.0, 1.0, 0.0], [0.0, 1.0, 2.0], [2.0, 1.0, 0.0]],
                triangles: vec![[0, 1, 2]],
            }),
            by: By::Triangles,
            ..Solids::default()
        }],
        levels: vec![Level {
            name: "yard".to_owned(),
            models: vec![LevelModel {
                name: "yard#Block".to_owned(),
                low: [0.0; 3],
                high: [2.0, 1.0, 2.0],
                drawn: true,
            }],
            things,
            source: 0,
        }],
    };
    thrum::__derive::carry_scenery(scenery.to_bytes().leak());
}

fn first() -> Vec<Thing> {
    let guard = Value::Words("guard".to_owned());
    vec![
        thing("House", [4.0, 0.0, 0.0], BLOCK),
        thing("House.001", [8.0, 0.0, 0.0], BLOCK),
        thing("Street", [0.0; 3], BLOCK),
        thing("Reference", [50.0, 0.0, 0.0], BLOCK),
        valued(
            thing("Chest.001", [1.0, 0.0, 5.0], BLOCK),
            &[("gold", Value::Whole(12)), ("open", Value::Whole(1))],
        ),
        thing("Chest.002", [3.0, 0.0, 5.0], BLOCK),
        thing("Start", [0.0, 0.0, 9.0], Kind::Mark),
        valued(
            thing("Watch", [6.0, 0.0, 6.0], Kind::Mark),
            &[("prefab", guard), ("courage", Value::Number(0.25))],
        ),
        thing(
            "Lantern",
            [0.0, 3.0, 0.0],
            Kind::Lamp(Lamp {
                color: [1.0; 3],
                candela: 64.0,
                reach: None,
                cone: None,
            }),
        ),
    ]
}

fn scene(scene: &mut Scene) {
    scene
        .level(YARD, WALLS)
        .layer("Str*", GROUND)
        .leave_out("Reference*")
        .spawns("Chest*", CHEST)
        .property("gold", |chest: &mut Chest, gold: u32| chest.gold = gold)
        .property("open", |chest: &mut Chest, open: bool| chest.open = open)
        .property("courage", |guard: &mut Guard, courage: Num| {
            guard.courage = courage;
        });
    scene.on_enter(arrive);
    scene.rules(walk);
}

/// The file is there before the scene's own rules.
fn arrive(level: Level3d<'_>, mut entities: Entities<'_>) {
    entities.spawn((Transform3d::from(level.mark(START)), Model::sphere(1)));
}

fn walk(mut guards: Query<'_, &mut Transform3d, With<Guard>>) {
    for at in &mut guards {
        at.position.x += num(0.5);
    }
}

fn game() -> Result<TestGame> {
    let setup = yard().scene(scene).test_setup();
    let ticks = std::num::NonZeroUsize::new(4).expect("some");
    setup.history_ticks(ticks).start()
}

fn yard() -> thrum::NewGame {
    let closed = Chest {
        gold: 1,
        open: false,
    };
    let shy = Guard { courage: Num::ZERO };
    let checked = RulesModule::declared(
        module_path!(),
        "crate::level_file",
        Some("yard rules"),
        None,
        (None, None, "sdk-fixtures", None),
    );
    Game::new("Yard")
        .add(checked)
        .prefab(CHEST, (closed,))
        .prefab(GUARD, (shy, Model::cylinder(1, 2)))
}

fn chests(game: &TestGame) -> Vec<(u32, bool, Vec3)> {
    let read = |entity| {
        let chest: Chest = game.get(entity).expect("a chest");
        let at: Transform3d = game.get(entity).expect("a place");
        (chest.gold, chest.open, at.position)
    };
    let found = game.find::<With<Chest>>();
    let mut found: Vec<_> = found.into_iter().map(read).collect();
    found.sort_by(|a, b| a.2.x.f32().total_cmp(&b.2.x.f32()));
    found
}

fn guard(game: &TestGame) -> (Num, Vec3) {
    let [guard] = game.find::<With<Guard>>()[..] else {
        panic!("one guard");
    };
    let own: Guard = game.get(guard).expect("a guard");
    let at: Transform3d = game.get(guard).expect("a place");
    (own.courage, at.position)
}

fn comes_in() -> Result {
    told(first());
    let mut game = game()?;
    let level = game.level3d();
    // Two houses, the street, the lamp and what is known of the file.
    assert_eq!(level.piece_count(), 5);
    let under = |x: f32, z: f32| {
        let from = vec3(num(x), 3, num(z));
        let hit = level.ray(from, from - vec3(0, 5, 0)).first_hit();
        hit.map(|hit| hit.layer)
    };
    assert_eq!(under(4.5, 0.5), Some(WALLS));
    assert_eq!(under(8.5, 0.5), Some(WALLS));
    assert_eq!(under(0.5, 0.5), Some(GROUND));
    assert_eq!(under(50.5, 0.5), None);
    // A chest is an entity, and no piece.
    assert_eq!(under(1.5, 5.5), None);
    let [rich, poor] = [vec3(1, 0, 5), vec3(3, 0, 5)];
    assert_eq!(chests(&game), [(12, true, rich), (1, false, poor)]);
    assert_eq!(game.count::<(With<Chest>, With<Model>)>(), 2);
    assert_eq!(guard(&game), (num(0.25), vec3(6, 0, 6)));
    assert_eq!(game.count::<(With<Guard>, With<Model>)>(), 1);
    game.step()?;
    assert_eq!(chests(&game).len(), 2);
    Ok(())
}

fn a_save_changes_what_changed() -> Result {
    told(first());
    let mut game = game()?;
    game.step()?;
    game.step()?;
    let walked = guard(&game).1;
    assert_eq!(walked, vec3(7, 0, 6));
    // One house moves, one chest goes, one comes, and one holds more.
    let mut second = first();
    second[1].place.at = [12.0, 0.0, 0.0];
    second.remove(5);
    second[4].values[0].1 = Value::Whole(99);
    second.push(thing("Chest.003", [5.0, 0.0, 5.0], BLOCK));
    told(second.clone());
    let before = game.digest();
    game.step()?;
    let after = game.digest();
    assert_ne!(before, after);
    game.rewind(1)?;
    assert_eq!(game.digest(), before);
    game.step()?;
    assert_eq!(game.digest(), after, "the same save does the same again");
    let level = game.level3d();
    let under = |x: f32| {
        let from = vec3(num(x), 3, num(0.5));
        level.ray(from, from - vec3(0, 5, 0)).first_hit().is_some()
    };
    assert!(under(4.5) && !under(8.5) && under(12.5));
    let [rich, new] = [vec3(1, 0, 5), vec3(5, 0, 5)];
    assert_eq!(chests(&game), [(99, true, rich), (1, false, new)]);
    assert_eq!(guard(&game).1, walked + vec3(num(0.5), 0, 0), "he walks on");
    // The guard is put somewhere else, and nothing else happens.
    second[6].place.at = [0.0, 0.0, 20.0];
    told(second);
    game.step()?;
    assert_eq!(guard(&game).1.z, 20);
    assert_eq!(chests(&game).len(), 2);
    let settled = game.level3d().piece_count();
    game.step()?;
    assert_eq!(game.level3d().piece_count(), settled);
    Ok(())
}

/// A scene has room for whatever its file holds, and keeps its own 256 pieces for its rules.
fn a_large_place_fits() -> Result {
    let row = (0_u16..600).map(|at| {
        let name = format!("House.{at:03}");
        thing(&name, [f32::from(at) * 3.0, 0.0, 0.0], BLOCK)
    });
    told(first().into_iter().chain(row).collect());
    let mut game = game()?;
    assert_eq!(game.level3d().piece_count(), 605);
    game.run(|mut level: LevelMut3d<'_>| {
        for at in 0..256 {
            level.add_box(vec3(at * 3, 9, 9), vec3(1, 1, 1), WALLS);
        }
    })?;
    assert_eq!(game.level3d().piece_count(), 861);
    Ok(())
}

fn hero() -> impl Spawn {
    (Transform3d::ORIGIN, Collider3d::sphere(1))
}

/// Whoever joins gets the level as it stands, with the guard where he has walked to.
fn a_guest_has_the_same_level() -> Result {
    told(first());
    let shared = || {
        let yard = yard().scene(|own: &mut Scene| {
            scene(own);
            own.players().spawn(hero);
        });
        yard.multiplayer(Multiplayer::players(1..=2))
    };
    let mut table = TestMatch::new(shared)?;
    table.step_for(seconds(0.5))?;
    let peer = table.join(Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(0.5))?;
    assert!(table.digests_agree());
    let guest = table.peer(peer);
    assert_eq!(guest.level3d().piece_count(), 5);
    assert_eq!(chests(guest).len(), 2);
    assert!(guard(guest).1.x > 20, "{:?}", guard(guest));
    Ok(())
}

fn refusals() {
    let refused = |at: usize, name: &str, value: Value| {
        let mut things = first();
        things[at].values = vec![(name.to_owned(), value)];
        told(things);
        game().err().expect("a refusal").to_string()
    };
    let unknown = refused(7, "prefab", Value::Words("gaurd".to_owned()));
    assert!(
        unknown.contains(r#"object "Watch" of level "yard""#)
            && unknown.contains(r#"nearest name is "guard""#),
        "{unknown}"
    );
    let wrong = refused(4, "gold", Value::Words("lots".to_owned()));
    assert!(
        wrong.contains(r#"object "Chest.001""#) && wrong.contains(r#""gold" is "lots""#),
        "{wrong}"
    );
    let other = refused(5, "courage", Value::Whole(1));
    assert!(
        other.contains("Guard") && other.contains(r#"prefab "chest""#),
        "{other}"
    );
}

pub(crate) fn play() -> Result {
    comes_in()?;
    a_save_changes_what_changed()?;
    a_guest_has_the_same_level()?;
    a_large_place_fits()?;
    refusals();
    Ok(())
}
