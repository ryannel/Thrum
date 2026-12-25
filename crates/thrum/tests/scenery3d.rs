//! What a game knows of its model files: how solid each is, and what a level file holds.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{RulesModule, TestGame};
use thrum_scenery::{By, Hull, Scenery, Solids, Surface};

const GROUND: Layer = Layer::new("ground");
const WALLS: Layer = Layer::new("walls");
/// A way through of two metres between two posts, under a lintel three metres up.
const GATE: ModelAsset = ModelAsset::new("gate", [-2.0, 0.0, -0.25], [2.0, 4.0, 0.25]);

/// A drum that lies along x, and a stool of a seat on four legs.
const DRUM: ModelAsset = ModelAsset::new("drum", [-0.5, 0.0, -0.4], [0.5, 0.8, 0.4]);
const STOOL: ModelAsset = ModelAsset::new("stool", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
/// A level file that holds one gate.
const LANE: LevelAsset = LevelAsset::new("lane");

/// An upright box as a model's file has it.
fn block(low: [f32; 3], high: [f32; 3]) -> Solids {
    let corner = |at: usize| {
        std::array::from_fn(|axis| {
            if at >> axis & 1 == 0 {
                low[axis]
            } else {
                high[axis]
            }
        })
    };
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let corners: Vec<[f32; 3]> = (0..8).map(corner).collect();
    let triangles = faces
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]);
    Solids {
        surface: Some(Surface {
            corners: corners.clone(),
            triangles: triangles.map(|own| own.map(u32::from)).collect(),
        }),
        hulls: vec![Hull {
            corners,
            faces: faces.map(|face| face.to_vec()).to_vec(),
        }],
        by: By::Triangles,
        ..Solids::default()
    }
}

/// Several boxes as one model.
fn blocks(model: &str, boxes: &[[[f32; 3]; 2]]) -> Solids {
    let mut whole = Solids {
        model: model.to_owned(),
        surface: Some(Surface::default()),
        ..Solids::default()
    };
    for &[low, high] in boxes {
        let own = block(low, high);
        let (surface, more) = (
            whole.surface.as_mut().expect("one"),
            own.surface.expect("one"),
        );
        let first = u32::try_from(surface.corners.len()).expect("few");
        surface.corners.extend(more.corners);
        let triangles = more.triangles.iter();
        surface
            .triangles
            .extend(triangles.map(|own| own.map(|corner| corner + first)));
        whole.hulls.extend(own.hulls);
    }
    whole
}

/// A drum of so many sides.
fn drum(sides: u8) -> Solids {
    let mut corners = Vec::new();
    for x in [-0.5, 0.5] {
        for side in 0..sides {
            let (sin, cos) = (f32::from(side) * std::f32::consts::TAU / f32::from(sides)).sin_cos();
            corners.push([x, 0.4 + 0.4 * cos, 0.4 * sin]);
        }
    }
    let mut faces = vec![
        (0..sides).rev().collect::<Vec<_>>(),
        (sides..2 * sides).collect(),
    ];
    faces.extend((0..sides).map(|side| {
        let next = (side + 1) % sides;
        vec![side, next, next + sides, side + sides]
    }));
    Solids {
        model: "drum".to_owned(),
        hulls: vec![Hull { corners, faces }],
        by: By::Triangles,
        ..Solids::default()
    }
}

/// Tell the program of its files, as `src/art.world` does.
fn told() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let gate = blocks(
            "gate",
            &[
                [[-2.0, 0.0, -0.25], [-1.0, 3.0, 0.25]],
                [[1.0, 0.0, -0.25], [2.0, 3.0, 0.25]],
                [[-2.0, 3.0, -0.25], [2.0, 4.0, 0.25]],
            ],
        );
        let leg = |x: f32, z: f32| [[x - 0.05, 0.0, z - 0.05], [x + 0.05, 0.9, z + 0.05]];
        let stool = blocks(
            "stool",
            &[
                [[-0.5, 0.9, -0.5], [0.5, 1.0, 0.5]],
                leg(-0.4, -0.4),
                leg(0.4, -0.4),
                leg(-0.4, 0.4),
                leg(0.4, 0.4),
            ],
        );
        let lane = thrum_scenery::Level {
            name: "lane".to_owned(),
            models: vec![thrum_scenery::LevelModel {
                name: "gate".to_owned(),
                low: [-2.0, 0.0, -0.25],
                high: [2.0, 4.0, 0.25],
                drawn: true,
            }],
            things: vec![thrum_scenery::Thing {
                name: "Gate".to_owned(),
                under: Vec::new(),
                place: thrum_scenery::Place {
                    at: [0.0, 0.0, 30.0],
                    ..thrum_scenery::Place::default()
                },
                kind: thrum_scenery::Kind::Model {
                    model: 0,
                    solid: thrum_scenery::Wish::AsItLooks,
                },
                values: Vec::new(),
            }],
            source: 0,
        };
        let scenery = Scenery {
            models: vec![gate, drum(16), stool],
            levels: vec![lane],
        };
        thrum::__derive::carry_scenery(scenery.to_bytes().leak());
    });
}

/// Where a test sends somebody who finds the way.
#[derive(Component)]
struct Sent(Vec3);

fn orders(mut walkers: Query<'_, (&mut Walker3d, &Sent)>) {
    for (walker, sent) in &mut walkers {
        walker.walk_to(sent.0);
    }
}

/// A wall across the yard with a gate in it.
fn walled(mut level: LevelMut3d<'_>) {
    level.add(Model::new(GATE), Transform3d::at(0, 0, 0), WALLS);
    for side in [-1, 1] {
        level.add_box(vec3(side * 11, 2, 0), vec3(18, 4, num(0.5)), WALLS);
    }
    let boxed = Transform3d::at(0, 0, 10);
    level.add(Model::new(GATE).as_box(), boxed, WALLS);
}

fn yard() -> TestGame {
    told();
    Game::new("Yard")
        .add(RulesModule::declared(
            module_path!(),
            "crate::scenery3d",
            Some("yard rules"),
            None,
            (None, None, "it", None),
        ))
        .component::<Sent>()
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            // The rule that brings a file in is the SDK's own, which a checked game has too.
            scene.level(LANE, WALLS);
            scene.on_enter(walled);
            scene.rules((orders, walkers3d::step, physics3d::step));
        })
        .test()
        .expect("the game starts")
}

#[test]
fn what_looks_open_is_open_to_a_step_a_ray_a_ball_and_the_camera() {
    let game = yard();
    let level = game.level3d();
    let (front, back) = (vec3(0, 1, 3), vec3(0, 1, -3));
    let body = Collider3d::capsule(0.35, 1.8).standing();
    let walks = |from: Vec3, step: Vec3| {
        let moved = level.move_shape(from, &body, step);
        moved.on((GROUND, WALLS)).position
    };
    let through = walks(vec3(0, num(0.01), 3), vec3(0, 0, -6));
    assert!((through.z + 3).abs() < num(0.05), "{through:?}");
    assert!(level.ray(front, back).first_hit().is_none());
    assert!(level.sweep_sphere(front, back, 0.5).first_hit().is_none());
    assert_eq!(level.solid_at(vec3(0, 1, 0)), None);
    // The post beside it, and the lintel above it.
    let stopped = walks(vec3(num(1.5), num(0.01), 3), vec3(0, 0, -6));
    assert!(stopped.z > num(0.5), "{stopped:?}");
    let post = level.ray(vec3(num(1.5), 1, 3), vec3(num(1.5), 1, -3));
    let hit = post.first_hit().expect("a post");
    assert!(
        (hit.point.z - num(0.25)).abs() < num(0.001),
        "{:?}",
        hit.point
    );
    let lintel = vec3(0, num(3.5), 3);
    assert!(
        level
            .ray(lintel, lintel - vec3(0, 0, 6))
            .first_hit()
            .is_some()
    );
    assert_eq!(level.solid_at(vec3(num(-1.5), 1, 0)), Some(WALLS));
    // The same model asked for as a box is shut.
    let boxed = vec3(0, 0, 10);
    assert!(level.ray(front + boxed, back + boxed).first_hit().is_some());
}

#[test]
fn a_guard_finds_the_way_through_a_gate() {
    let mut game = yard();
    let body = Collider3d::capsule(0.35, 1.8).standing();
    let sent = Sent(vec3(6, 0, -4));
    let guard = (Transform3d::at(6, 0, 4), body, Walker3d::new(), sent);
    let guard = game.spawn(guard).expect("a guard");
    let mut crossed = None;
    for _ in 0..900 {
        game.step().expect("a tick");
        let at = game.get::<Transform3d>(guard).expect("a place").position;
        if at.z < 0 && crossed.is_none() {
            crossed = Some(at.x);
        }
        if game.get::<Walker3d>(guard).expect("a walker").arrived() {
            break;
        }
    }
    let x = crossed.expect("the guard crosses the wall");
    assert!(x.abs() < 1, "it went over the wall at {x:?}");
    assert!(game.get::<Walker3d>(guard).expect("a walker").arrived());
}

#[test]
fn a_model_that_moves_rolls_stands_and_is_open_as_it_looks() {
    let mut game = yard();
    let body = |model: Model, at: Vec3, turn: i32, velocity: Vec3| {
        let place = Transform3d::from(at).turned_y(Angle::degrees(turn));
        let body = Body3d::dynamic().moving(velocity);
        (place, model, model.collider(), body)
    };
    let boxed = Model::new(DRUM).as_box();
    assert_eq!(boxed.collider(), Collider3d::cuboid(1, 0.8, 0.8).standing());
    let push = vec3(0, 0, num(-2.0));
    let rolls = game
        .spawn(body(Model::new(DRUM), vec3(-6, 0, 30), 0, push))
        .unwrap();
    let slides = game.spawn(body(boxed, vec3(-10, 0, 30), 0, push)).unwrap();
    let stool = game
        .spawn(body(
            Model::new(STOOL),
            vec3(6, num(0.02), 30),
            30,
            Vec3::ZERO,
        ))
        .unwrap();
    // One stool on another, by its legs.
    let above = game
        .spawn(body(
            Model::new(STOOL),
            vec3(6, num(1.04), 30),
            30,
            Vec3::ZERO,
        ))
        .unwrap();
    for _ in 0..120 {
        game.step().unwrap();
    }
    let at = |own: Entity| game.get::<Transform3d>(own).unwrap().position;
    assert!(
        at(rolls).z < num(28.3),
        "the drum rolled to {:?}",
        at(rolls)
    );
    assert!(at(slides).z > num(29.5), "the box slid to {:?}", at(slides));
    assert!(at(stool).y.abs() < num(0.02), "{:?}", at(stool));
    assert!((at(above).y - 1).abs() < num(0.03), "{:?}", at(above));
    // Under the seat, between the legs, is open. The seat is not.
    let open = game.run(|space: Space3d<'_>| {
        let hits = [num(0.5), num(0.95)].map(|height| {
            let from = vec3(6, height, 32);
            let way = space.ray(from, from - vec3(0, 0, 4));
            way.first_hit().is_none()
        });
        hits
    });
    assert_eq!(open.unwrap(), [true, false]);
    // The level file brought its gate.
    let level = game.level3d();
    let post = vec3(num(1.5), 1, 33);
    assert!(level.ray(post, post - vec3(0, 0, 6)).first_hit().is_some());
}

#[test]
fn a_level_file_comes_in_and_a_save_changes_what_changed() {
    crate::fixture("level_file", &[]);
}
