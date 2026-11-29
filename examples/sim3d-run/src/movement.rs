use std::fmt::Write;

use thrum_core::profile::Number;
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, MoveIndex, MoveResult, MoveScene, MoveSettings,
    MoveSurface, MoveTarget, PieceBuilder, Shape, Surface, Vector3, move_shape,
};

use crate::{number, vector};

const ZERO: Number = Number::ZERO;
const ORIGIN: Vector3 = Vector3::ZERO;
const ONE: Number = Number::ONE;

fn n(value: i32) -> Number {
    Number::from_i32(value)
}

fn v(x: i32, y: i32, z: i32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn cuboid(center: Vector3, half_size: Vector3) -> Shape {
    let [x, y, z] = Vector3::AXES;
    Shape::Cuboid {
        center,
        half_edges: [x * half_size.x, y * half_size.y, z * half_size.z],
    }
}

fn level(shapes: &[Shape]) -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let pieces = shapes
        .iter()
        .map(|shape| {
            let Shape::Cuboid { center, half_edges } = *shape else {
                unreachable!("fixture box")
            };
            builder
                .solid_box(0, center, half_edges)
                .expect("fixture piece")
        })
        .collect::<Vec<_>>();
    FixedLevel::assemble(&pieces)
}

fn index(shape: Shape) -> ColliderIndex {
    let mut index = ColliderIndex::default();
    index
        .build(&[Collider { slot: 7, shape }])
        .expect("fixture collider");
    index
}

fn surface(output: &mut String, value: Option<MoveSurface>) {
    let Some(value) = value else {
        output.push_str(" none");
        return;
    };
    match value.target {
        MoveTarget::Fixed(id) => {
            let triangle = id
                .triangle
                .map_or_else(|| "-".to_owned(), |id| id.to_string());
            write!(output, " fixed {} {triangle}", id.piece).expect("writing to a String");
        }
        MoveTarget::Indexed { index, slot } => {
            write!(output, " indexed {index} {slot}").expect("writing to a String");
        }
    }
    output.push(' ');
    output.push_str(match value.class {
        Surface::Floor => "floor",
        Surface::Wall => "wall",
        Surface::Ceiling => "ceiling",
    });
    vector(output, value.normal);
    vector(output, value.point);
}

fn row(output: &mut String, name: &str, answer: &MoveResult) {
    write!(
        output,
        "move/{name} {} {}",
        u8::from(answer.blocked),
        answer.pair_tests
    )
    .expect("writing to a String");
    vector(output, answer.end);
    vector(output, answer.velocity);
    for value in [
        answer.resting.floor,
        answer.resting.wall,
        answer.resting.ceiling,
    ] {
        surface(output, value);
    }
    write!(output, " contacts {}", answer.contacts().len()).expect("writing to a String");
    for contact in answer.contacts() {
        surface(output, Some(contact.surface));
        number(output, contact.depth);
        vector(output, contact.mover_position);
        number(output, contact.fraction);
        vector(output, contact.motion_left);
    }
    write!(output, " legs {}", answer.legs().len()).expect("writing to a String");
    for leg in answer.legs() {
        vector(output, leg.start);
        vector(output, leg.end);
        number(output, leg.start_time);
        number(output, leg.end_time);
    }
    output.push('\n');
}

fn append_walls(output: &mut String) {
    let half = ONE / n(2);
    let sphere = Shape::Sphere {
        center: ORIGIN,
        radius: ONE,
    };
    let capsule = Shape::Capsule {
        ends: [ORIGIN, v(0, 1, 0)],
        radius: half,
    };
    let wall = cuboid(v(3, 0, 0), v(1, 8, 8));
    let ceiling = cuboid(v(0, 3, 0), v(8, 1, 8));
    let fixed = level(&[wall]);
    let indexed = index(ceiling);
    for (case, mover, motion, velocity, indexes) in [
        ("sphere/slide", sphere, v(3, 0, 3), v(4, 1, 3), &[][..]),
        ("capsule/stop", capsule, v(6, 0, 0), v(4, 1, 3), &[][..]),
        (
            "capsule/crease-level-index",
            capsule,
            v(3, 2, 3),
            v(4, 3, 2),
            &[MoveIndex {
                index: &indexed,
                omit: None,
            }][..],
        ),
    ] {
        let scene = MoveScene {
            fixed: Some((&fixed, 1)),
            indexes,
        };
        row(
            output,
            case,
            &move_shape(mover, motion, velocity, scene, MoveSettings::default())
                .expect("valid move fixture"),
        );
    }

    let indexed = index(sphere.translated(v(1, 0, 0)));
    let scene = MoveScene {
        fixed: None,
        indexes: &[MoveIndex {
            index: &indexed,
            omit: None,
        }],
    };
    row(
        output,
        "sphere/deep-start",
        &move_shape(
            sphere,
            v(-2, 0, 0),
            v(-2, 0, 0),
            scene,
            MoveSettings::default(),
        )
        .expect("valid move fixture"),
    );
}

fn append_ground(output: &mut String) {
    let half = ONE / n(2);
    let floor = cuboid(v(-4, -1, 0), v(4, 1, 5));
    let plat = |top| cuboid(Vector3::new(n(4), top - ONE, ZERO), v(4, 1, 5));
    for (name, offset, start_gap, next_top, step_height, snap_distance) in [
        ("cuboid/seam-origin", ORIGIN, ZERO, ZERO, ZERO, ZERO),
        (
            "cuboid/seam-corner",
            v(32_720, 32_720, 32_720),
            ZERO,
            ZERO,
            ZERO,
            ZERO,
        ),
        ("cuboid/climb", ORIGIN, ZERO, n(29) / n(64), half, ZERO),
        (
            "cuboid/refused-step",
            ORIGIN,
            ZERO,
            n(29) / n(64),
            n(13) / n(32),
            ZERO,
        ),
        (
            "cuboid/snap",
            ORIGIN,
            n(3) / n(256),
            -n(113) / n(256),
            ZERO,
            half,
        ),
    ] {
        let start = offset + Vector3::new(-ONE, half + start_gap, ZERO);
        let mover = cuboid(start, Vector3::new(half, half, half));
        let fixed = level(&[floor.translated(offset), plat(next_top).translated(offset)]);
        let scene = MoveScene {
            fixed: Some((&fixed, 1)),
            indexes: &[],
        };
        let motion = v(2, 0, 0);
        let settings = MoveSettings {
            step_height,
            snap_distance,
            ..MoveSettings::default()
        };
        row(
            output,
            name,
            &move_shape(mover, motion, motion, scene, settings).expect("valid move fixture"),
        );
    }
}

pub(crate) fn append_move(output: &mut String) {
    append_walls(output);
    append_ground(output);
}
