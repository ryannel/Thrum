//! What a level file spawns: a body that has its shape from the file, and what hangs under an
//! object goes where that goes.

use thrum::{RulesModule, TestGame, prelude::*};
use thrum_scenery::{Kind, Lamp, Level, LevelModel, Place, Scenery, Thing, Value, Wish};

const YARD: LevelAsset = LevelAsset::new("yard");
const WALLS: Layer = Layer::new("walls");
const LID: Part = Part::new("Lid");
const HANDLE: Part = Part::new("Handle");
const HINGE: Part = Part::new("Hinge");
const GLOW: Part = Part::new("Glow");

prefabs! {
    const CHEST: Prefab = "chest";
    const LOOSE: Prefab = "loose";
    const CART: Prefab = "cart";
    const TORCH: Prefab = "torch";
}

#[derive(Component)]
struct Chest;

#[derive(Component)]
struct Cart;

#[derive(Component)]
struct Torch;

const FLOOR: u32 = 0;
const BOX: u32 = 1;
const LID_BOX: u32 = 2;

fn copy(model: u32) -> Kind {
    let solid = Wish::AsItLooks;
    Kind::Model { model, solid }
}

fn thing(path: &str, at: [f32; 3], kind: Kind) -> Thing {
    let mut under: Vec<_> = path.split('/').map(str::to_owned).collect();
    let name = under.pop().expect("a name");
    let place = Place {
        at,
        ..Place::default()
    };
    Thing {
        name,
        under,
        place,
        kind,
        values: Vec::new(),
    }
}

fn model(name: &str, low: [f32; 3], high: [f32; 3]) -> LevelModel {
    LevelModel {
        name: format!("yard#{name}"),
        low,
        high,
        drawn: true,
    }
}

fn told(things: Vec<Thing>) {
    let level = Level {
        name: "yard".to_owned(),
        models: vec![
            model("Floor", [-20.0, -1.0, -20.0], [20.0, 0.0, 20.0]),
            model("Box", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]),
            model("Lid", [-0.5, 0.0, -0.5], [0.5, 0.2, 0.5]),
        ],
        things,
        source: 0,
    };
    let scenery = Scenery {
        levels: vec![level],
        ..Scenery::default()
    };
    thrum::__derive::carry_scenery(scenery.to_bytes().leak());
}

fn lamp() -> Kind {
    Kind::Lamp(Lamp {
        color: [1.0; 3],
        candela: 64.0,
        reach: Some(9.0),
        cone: None,
    })
}

/// A chest over the floor, with a hinge, a lid on it with a handle, and a lamp inside.
fn first() -> Vec<Thing> {
    let mut lid = thing("Chest/Hinge/Lid.001", [0.0, 6.0, 0.0], copy(LID_BOX));
    lid.place.size = [1.0, 0.5, 1.0];
    vec![
        thing("Floor", [0.0; 3], copy(FLOOR)),
        thing("Chest", [0.0, 5.0, 0.0], copy(BOX)),
        thing("Chest/Hinge", [0.0, 6.0, 0.5], Kind::Mark),
        lid,
        thing("Chest/Hinge/Lid.001/Handle", [0.0, 6.1, -0.5], Kind::Mark),
        thing("Chest/Glow", [0.0, 5.5, 0.0], lamp()),
        thing("Cart", [8.0, 0.0, 0.0], Kind::Mark),
        thing("Cart/Load", [8.0, 0.0, 0.0], copy(BOX)),
        thing("Cart/Load.001", [8.0, 1.0, 0.0], copy(BOX)),
        thing("Cart/Ivy", [8.0, 2.0, 0.0], copy(BOX)),
        thing("Torch", [-8.0, 2.0, 0.0], lamp()),
    ]
}

fn yard(loose: PrefabDef) -> thrum::NewGame {
    let checked = RulesModule::declared(
        module_path!(),
        "crate::level_bodies",
        Some("yard rules"),
        None,
        (None, None, "sdk-fixtures", None),
    );
    Game::new("Yard")
        .add(checked)
        .prefab(CHEST, PrefabDef::new((Chest, Body3d::dynamic())))
        .prefab(CART, (Cart,))
        .prefab(TORCH, (Torch,))
        .prefab(LOOSE, loose)
}

fn scene(scene: &mut Scene) {
    scene
        .level(YARD, WALLS)
        .look_only("Ivy*")
        .spawns("Chest*", CHEST)
        .spawns("Cart", CART)
        .spawns("Torch", TORCH);
    scene.rules(physics3d::step);
}

fn started() -> Result<TestGame> {
    yard(PrefabDef::new(())).scene(scene).test()
}

/// Where the parts of a chest are in the world: the chest, its hinge, lid, handle and lamp.
fn parts(game: &mut TestGame) -> Result<[Vec3; 5]> {
    let chest = game.single::<With<Chest>>()?;
    game.run(move |family: Family<'_>| {
        let hinge = family.part(chest, HINGE);
        let lid = family.part(hinge, LID);
        let all = [
            chest,
            hinge,
            lid,
            family.part(lid, HANDLE),
            family.part(chest, GLOW),
        ];
        all.map(|own| family.world3d(own).position)
    })
}

fn near(at: Vec3, to: Vec3) {
    assert!(at.distance(to) < num(0.03), "{at:?} is not at {to:?}");
}

fn a_chest_falls_with_its_lid() -> Result {
    told(first());
    let mut game = started()?;
    let from = parts(&mut game)?;
    assert_eq!(from[2], vec3(0, 6, 0));
    assert_eq!(from[3], vec3(0, num(6.1), num(-0.5)));
    game.step_for(seconds(3))?;
    let to = parts(&mut game)?;
    near(to[0], Vec3::ZERO);
    near(to[2], vec3(0, 1, 0));
    near(to[4], vec3(0, num(0.5), 0));
    // The lid is no piece of the level, and is solid as a part of the chest.
    let level = game.level3d();
    let down = |x: f32| {
        level
            .ray(vec3(num(x), 9, 0), vec3(num(x), -1, 0))
            .first_hit()
    };
    assert_eq!(down(0.0).map(|hit| hit.point.y), Some(Num::ZERO));
    assert_eq!(down(8.0).map(|hit| hit.point.y), Some(Num::ZERO));
    let chest = game.single::<With<Chest>>()?;
    let hit = game.run(|space: Space3d<'_>| {
        let hit = space.ray(vec3(0, 9, 0), vec3(0, -1, 0)).first_hit();
        hit.map(|hit| (hit.entity, hit.point))
    })?;
    let (entity, point) = hit.expect("the lid");
    assert_eq!(entity, Some(chest));
    near(point, vec3(0, num(1.1), 0));
    // The marks of the level are still where the file has them.
    let hinge = game.level3d().mark(Mark::new("Hinge"));
    assert_eq!(hinge, vec3(0, 6, num(0.5)));
    let lamps = game.count::<With<Light3d>>();
    assert_eq!(lamps, 2, "one in the chest and the torch's own");
    let models = game.count::<With<Model>>();
    assert_eq!(models, 5, "a chest and its lid, and a load of three");
    game.run(move |mut entities: Entities<'_>| entities.despawn(chest))?;
    assert_eq!(game.count::<With<Model>>(), 3);
    assert_eq!(game.count::<With<Light3d>>(), 1);
    Ok(())
}

fn a_cart_is_as_solid_as_its_load() -> Result {
    told(first());
    let mut game = started()?;
    let cart = game.single::<With<Cart>>()?;
    let top = |game: &mut TestGame| {
        let hit =
            game.run(|space: Space3d<'_>| space.ray(vec3(8, 9, 0), vec3(8, -1, 0)).first_hit())?;
        Result::Ok(hit.map(|hit| (hit.entity, hit.point.y)))
    };
    // The ivy is only drawn.
    let (entity, high) = top(&mut game)?.expect("the load");
    assert_eq!(entity, Some(cart));
    assert!((high - 2).abs() < num(0.001), "{high:?}");
    // A save that takes a part of the load down changes the cart, and the chest falls on.
    let mut second = first();
    second.remove(8);
    game.step_for(seconds(1))?;
    let fallen = parts(&mut game)?[0].y;
    told(second);
    game.step()?;
    let (_, high) = top(&mut game)?.expect("the load");
    assert!((high - 1).abs() < num(0.001), "{high:?}");
    assert!(parts(&mut game)?[0].y <= fallen);
    Ok(())
}

fn refusals() {
    let refused = |change: &dyn Fn(&mut Vec<Thing>)| {
        let mut things = first();
        change(&mut things);
        told(things);
        started().err().expect("a refusal").to_string()
    };
    let far = refused(&|things| things[8].place.at[0] = 1e5);
    assert!(
        far.contains("T0636")
            && far.contains(r#"object "Load.001" of level "yard""#)
            && far.contains("it reaches 100001 m from the origin"),
        "{far}"
    );
    let large = refused(&|things| things[0].place.size = [1e4; 3]);
    assert!(large.contains(r#"object "Floor""#), "{large}");
    let empty = refused(&|things| things.push(thing("Chest.007", [3.0; 3], Kind::Mark)));
    assert!(
        empty.contains(r#"object "Chest.007""#) && empty.contains("a Body3d with no Collider3d"),
        "{empty}"
    );
    // A far thing that nobody can reach is only drawn.
    let mut things = first();
    things[9].place.at = [1e5, 0.0, 0.0];
    told(things);
    started().expect("a far ivy");
    // A body that nothing gives a shape is refused as ever, unless an object asks for it by name.
    told(first());
    let body = || PrefabDef::new((Body3d::dynamic(),));
    let bare = yard(body()).scene(scene).test().err().expect("a refusal");
    assert!(
        bare.to_string()
            .contains("prefab loose: a Body3d with no Collider3d"),
        "{bare}"
    );
    let mut things = first();
    things[8].values = vec![("prefab".to_owned(), Value::Words("loose".to_owned()))];
    told(things);
    yard(body())
        .scene(scene)
        .test()
        .expect("its shape is the object's");
}

/// The command prints these lines as its notes.
fn what_nobody_takes_is_told() {
    let mut things = first();
    things[1].values = vec![("gold".to_owned(), Value::Whole(3))];
    told(things);
    let told = yard(PrefabDef::new(())).scene(|scene: &mut Scene| {
        scene
            .level(YARD, WALLS)
            .layer("Flor", WALLS)
            .spawns("Chset*", CART)
            .spawns("Chest*", CHEST);
        scene.rules(physics3d::step);
    });
    let told = told.__unread();
    for line in [
        r#"level "yard": no object is called "Flor"; the nearest is "Floor""#,
        r#"level "yard": no object is called "Chset*"; the nearest is "Chest""#,
        r#"object "Chest" of level "yard": its property "gold" is given to nothing"#,
    ] {
        assert!(
            told.iter().any(|own| own.starts_with(line)),
            "{line} in {told:?}"
        );
    }
}

fn a_recording_of_another_yard_says_so() -> Result {
    told(first());
    let record = || {
        let mut game = started()?;
        game.start_recording()?;
        game.step_for(seconds(1))?;
        Result::Ok(game.finish_recording().expect("a recording"))
    };
    let (same, run) = (record()?, record()?);
    let play = |run| yard(PrefabDef::new(())).scene(scene).play_run(run);
    play(same)?;
    let mut second = first();
    second[1].place.at[0] = 2.0;
    told(second);
    let said = play(run).err().expect("another yard").to_string();
    assert!(
        said.contains("begins otherwise") && said.contains("level file"),
        "{said}"
    );
    Ok(())
}

pub(crate) fn play() -> Result {
    a_recording_of_another_yard_says_so()?;
    a_chest_falls_with_its_lid()?;
    a_cart_is_as_solid_as_its_load()?;
    refusals();
    what_nobody_takes_is_told();
    Ok(())
}
