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
        let scenery = Scenery {
            models: vec![gate],
            levels: Vec::new(),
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
fn a_level_file_comes_in_and_a_save_changes_what_changed() {
    crate::fixture("level_file", &[]);
}
