use std::collections::HashMap;

use super::*;
use thrum_core::profile::{StateBytes, StateDecode, StateEncode, StateReader};

use crate::{Material, data::Stored};

/// Every way to make a shape, with one of each that its words change.
fn all() -> Vec<Model> {
    let bent = [[0, 0, 0], [0, 2, 0], [3, 2, 0]];
    let hung = [[0.0, 2.0, 0.0], [1.0, 1.5, 0.3], [2.0, 2.0, 0.0]];
    let vase = [[0.05, 0.0], [0.1, 0.12], [0.03, 0.25], [0.05, 0.3]];
    let round_hole = [
        [0.0, 0.0, 0.5],
        [0.5, 0.0, 0.0],
        [0.0, 0.0, -0.5],
        [-0.5, 0.0, 0.0],
        [0.0, 0.0, 0.5],
    ];
    vec![
        Model::cuboid(2, 1, 1).rounded(0.1),
        Model::cuboid(2, 1, 1).hollow(0.05),
        Model::cuboid(2, 1, 1).rounded(0.04).hollow(0.1),
        Model::cuboid(4, 3, 4).tapered(0),
        Model::cylinder(0.12, 0.25).tapered(1.3).hollow(0.004),
        Model::cylinder(0.5, 1).rounded(0.1),
        Model::cone(0.5, 1).rounded(0.05),
        Model::ring(0.5, 0.1),
        Model::lathe([[0.03, 0.0], [0.04, 0.09]]).hollow(0.004),
        Model::lathe(vase),
        Model::lathe(vase).smooth(),
        Model::lathe(vase).smooth().hollow(0.006),
        Model::pipe(bent, 0.05),
        Model::pipe(hung, 0.02).smooth(),
        Model::pipe(round_hole, 0.02).smooth(),
        Model::band(hung, 0.3, 0.01),
        Model::arch(3, 3, 0.5, 0.6),
        Model::stairs(1.2, 0.6, 0.9, 3),
        Model::capsule(0.3, 1.8).whole_capsule(),
    ]
}

fn bytes(model: &Model) -> Vec<u8> {
    let mut bytes = StateBytes::new(4_096);
    bytes.record(|digest| Stored(*model).encode(digest));
    bytes.into_bytes().unwrap()
}

fn made(model: &Model) -> &'static Shape {
    let Solid::Made(made) = model.solid else {
        panic!("{model:?} is a made shape");
    };
    made.0
}

fn places(built: &Built) -> impl Fn(u32) -> [i32; 3] {
    // A tenth of a millimetre, which closes what rounding opens.
    let round = |at: Num| (at * 10_000).round().to_i32();
    move |corner| {
        let at = built.corners[corner as usize].at;
        [round(at.x), round(at.y), round(at.z)]
    }
}

#[test]
fn every_shape_is_closed_and_faces_outward_with_true_normals() {
    for model in all() {
        for sides in [8, 32] {
            let built = made(&model).build(|_| sides);
            let place = places(&built);
            let mut edges = HashMap::new();
            let mut volume = 0.0;
            for face in &built.triangles {
                let [a, b, c] = face.map(|corner| built.corners[corner as usize]);
                let out = (b.at - a.at).cross(c.at - a.at);
                volume += a.at.dot(b.at.cross(c.at)).float() / 6.0;
                let mean = (a.normal + b.normal + c.normal).normalized_or_zero();
                assert!(
                    out.normalized_or_zero().dot(mean) > 0.5 || out.length() < num(1e-6),
                    "{model:?} with {sides}: {a:?} {b:?} {c:?}"
                );
                for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                    let ends = [place(face[from]), place(face[to])];
                    if ends[0] != ends[1] {
                        *edges.entry(ends).or_insert(0) += 1;
                        *edges.entry([ends[1], ends[0]]).or_insert(0) -= 1;
                    }
                }
            }
            let open = edges.values().filter(|count| **count != 0).count();
            assert_eq!(open, 0, "{model:?} with {sides} sides is open");
            assert!(volume > 0.0, "{model:?} is inside out");
            for corner in &built.corners {
                let long = corner.normal.length();
                assert!((long - 1).abs() < num(1e-2), "{model:?} {corner:?}");
            }
        }
    }
}

#[test]
fn a_shape_is_as_large_as_it_was_asked_to_be() {
    let near = |model: Model, want: [f32; 3]| {
        let size = model.size.f32();
        let close = size.iter().zip(want).all(|(a, b)| (a - b).abs() < 2e-3);
        assert!(close, "{model:?}: {size:?}");
    };
    near(
        Model::cuboid(2, 1, 0.5).rounded(0.1).hollow(0.05),
        [2.0, 1.0, 0.5],
    );
    near(Model::ring(0.5, 0.1), [1.0, 0.1, 1.0]);
    near(Model::arch(3, 2.5, 0.5, 0.4), [3.0, 2.5, 0.5]);
    near(Model::stairs(1.2, 0.6, 0.9, 3), [1.2, 0.6, 0.9]);
    near(Model::pipe([[0, 0, 0], [0, 0, -2]], 0.1), [0.2, 0.2, 2.0]);
    near(Model::cylinder(0.5, 2).tapered(0.5), [1.0, 2.0, 1.0]);
    // A size that was set stays through the words after it.
    near(
        Model::cylinder(0.5, 2)
            .hollow(0.1)
            .size(3, 4, 5)
            .rounded(0.05),
        [3.0, 4.0, 5.0],
    );
}

#[test]
fn a_shape_is_kept_once_and_told_apart_by_what_it_is_made_from() {
    let cup = |wall: f32| Model::lathe([[0.03, 0.0], [0.04, 0.09]]).hollow(wall);
    assert_eq!(cup(0.004), cup(0.004));
    assert_eq!(made(&cup(0.004)).id(), made(&cup(0.004)).id());
    assert_ne!(cup(0.004), cup(0.005));
    assert_ne!(made(&cup(0.004)).id(), made(&cup(0.005)).id());
    // Nothing that is no number, nor more points than there are, breaks one.
    let _ = Model::pipe([[f32::NAN, 0.0, 0.0], [0.0, f32::INFINITY, 0.0]], f32::NAN);
    let _ = Model::pipe((0..999).map(|at| [at, 0, 0]), 0.1).smooth();
    let _ = Model::lathe([[0.0; 2]; 0]);
    let _ = Model::band([[0.0; 3]; 3], 0, 0);
}

#[test]
fn a_shape_keeps_a_fitting_collider_of_a_few_parts() {
    for model in all() {
        let shape = made(&model);
        let parts = shape.colliders(vec3(1, 1, 1));
        assert!((1..=8).contains(&parts.len()), "{model:?}: {}", parts.len());
        // The parts together reach as far as the shape does, and not much farther.
        let half = shape.size() / 2;
        let spare = num(0.06) + half.length() / 6;
        for (way, want) in [(Vec3::X, half.x), (Vec3::UP, half.y), (Vec3::Z, half.z)] {
            // Turned until that way is down.
            let quarter = Angle::degrees(90);
            let turn = Rot3::about(way.cross(Vec3::UP) + Vec3::Z * way.y, -quarter);
            for turn in [turn, turn * turn * turn] {
                let turn = if way.y == 1 { turn * turn } else { turn };
                let reach = -Collider3d::compound(&parts).turned(turn).lowest();
                assert!(
                    (reach - want).abs() < spare,
                    "{model:?} reaches {reach:?} for {want:?} along {way:?}"
                );
            }
        }
    }
}

#[test]
fn a_shape_is_the_box_around_it_when_a_game_asks() {
    let arch = Model::arch(3, 2, 0.5, 0.6).standing();
    assert_eq!(
        arch.as_box().collider(),
        Model::cuboid(3, 2, 0.5).standing().collider()
    );
    assert_ne!(arch.collider(), arch.as_box().collider());
}

#[test]
fn a_shape_lies_and_leans_on_the_ground_that_it_stands_on() {
    let low = |model: Model| {
        let model = model.standing();
        let up = model.facing().inverse().rotate(Vec3::UP);
        let shape = made(&model);
        (model.centre().y - shape.support(-up, vec3(1, 1, 1))).float()
    };
    for model in [
        Model::cylinder(0.2, 3).rounded(0.01).lying(),
        Model::cuboid(0.4, 3, 0.05)
            .rounded(0.01)
            .leaning(Angle::degrees(15)),
        Model::ring(0.5, 0.1).leaning(Angle::degrees(80)),
        Model::lathe([[0.05, 0.0], [0.1, 0.12], [0.03, 0.25]]).lying(),
    ] {
        assert!(low(model).abs() < 1e-3, "{model:?}: {}", low(model));
    }
    // Its top goes ahead, and then where it is turned.
    let log = Model::cylinder(0.2, 3).lying();
    let top = |model: Model| model.facing().rotate(Vec3::UP);
    assert!(top(log).distance(-Vec3::Z) < num(1e-3));
    assert!(top(log.turned_y(Angle::degrees(90))).distance(-Vec3::X) < num(1e-3));
}

#[test]
fn a_path_starts_at_the_entity() {
    let pipe = Model::pipe([[0, 0, 0], [0, 2, 0], [3, 2, 0]], 0.05);
    let middle = pipe.centre();
    // Its bar is 0.1 m thick on every side of its points.
    assert!(
        middle.distance(vec3(1.475, 1.025, 0)) < num(1e-3),
        "{middle:?}"
    );
}

#[test]
fn a_shape_and_its_surface_come_back_from_a_save_and_old_ones_still_read() {
    let brick = Material::brick(crate::Color::RED)
        .aged(0.4)
        .turned(Angle::degrees(30));
    for model in all() {
        let model = model.material(brick).leaning(Angle::degrees(20));
        for model in [model, model.as_box()] {
            let bytes = bytes(&model);
            let mut reader = StateReader::new(&bytes, 4_096).unwrap();
            assert_eq!(Stored::<Model>::decode(&mut reader).unwrap().0, model);
        }
    }
    // A model that uses nothing new is written as it was before there was any of it.
    let old = Model::cuboid(1, 2, 3);
    let standing = bytes(&old.standing());
    let mut changed: Vec<_> = bytes(&old).into_iter().zip(&standing).collect();
    changed.retain(|(before, after)| before != *after);
    assert_eq!(changed, [(0, &1)], "one byte says that it stands");
    assert_eq!(
        standing.last_chunk(),
        Some(&[0, 0]),
        "one material all over, and no clip"
    );
}
