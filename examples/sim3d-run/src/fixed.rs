use std::fmt::Write;

use thrum_core::profile::Number;
use thrum_sim3d::{
    FixedLevel, Heightfield, MeshPlacement, MeshSource, Piece, PieceBuilder, PrimitiveId, RayMode,
    Shape, SweepMode, Vector3,
};

use crate::{inputs::Inputs, number, vector};

const FIXED_INPUTS: &str = include_str!("../tests/fixtures/fixed-inputs.txt");

pub(crate) fn append_fixed(output: &mut String) {
    let mut pieces = Vec::new();
    let mut level = FixedLevel::default();
    let mut builder = PieceBuilder::default();
    for row in FIXED_INPUTS.lines() {
        let mut input = Inputs(row.split_ascii_whitespace());
        let id = input.token();
        let operation = input.token();
        write!(output, "{id} {operation}").expect("writing to a String");
        match operation {
            "mesh" | "heightfield" | "box" => {
                pieces.push(build_piece(output, &mut builder, operation, &mut input));
            }
            "recipe" => {
                let recipe: Vec<_> = input
                    .0
                    .by_ref()
                    .map(|id| pieces[id.parse::<usize>().expect("piece number")].clone())
                    .collect();
                level = FixedLevel::assemble(&recipe);
            }
            _ => answer(output, &level, operation, &mut input),
        }
        assert!(input.0.next().is_none(), "trailing input: {row}");
        output.push('\n');
    }
}

fn build_piece(
    output: &mut String,
    builder: &mut PieceBuilder,
    kind: &str,
    input: &mut Inputs<'_>,
) -> Piece {
    let layer = input.token().parse().expect("layer number");
    match kind {
        "mesh" => {
            let mesh = MeshSource::decode(&packet(input.token())).expect("valid mesh source");
            write_packet(output, &mesh.encode());
            builder
                .mesh(
                    layer,
                    &mesh,
                    MeshPlacement {
                        origin: input.vector(),
                        axes: std::array::from_fn(|_| input.vector()),
                    },
                )
                .expect("valid placed mesh")
        }
        "heightfield" => {
            let grid =
                Heightfield::decode(&packet(input.token())).expect("valid heightfield source");
            write_packet(output, &grid.encode());
            for (id, corners) in grid.triangles().enumerate() {
                write!(output, " {id}").expect("writing to a String");
                for corner in corners {
                    vector(output, corner);
                }
            }
            builder.heightfield(layer, grid).expect("valid layer")
        }
        "box" => {
            let Shape::Cuboid { center, half_edges } = input.shape() else {
                panic!("expected a solid box");
            };
            builder
                .solid_box(layer, center, half_edges)
                .expect("valid box")
        }
        _ => unreachable!("piece operation"),
    }
}

fn answer(output: &mut String, level: &FixedLevel, operation: &str, input: &mut Inputs<'_>) {
    let layers = u64::from_str_radix(input.token(), 16).expect("layer mask");
    match operation {
        "overlap" => {
            let mut answers = Vec::new();
            level
                .overlap(input.shape(), layers, &mut answers)
                .expect("valid overlap");
            for hit in answers {
                primitive(output, hit.id);
                number(output, hit.distance_squared);
            }
        }
        "ray" => {
            let mode = match input.token() {
                "all" => RayMode::All,
                "first" => RayMode::First,
                other => panic!("unknown ray mode {other}"),
            };
            let mut answers = Vec::new();
            level
                .ray(input.vector(), input.vector(), layers, mode, &mut answers)
                .expect("valid ray");
            for entry in answers {
                let hit = entry.hit;
                primitive(output, entry.id);
                contact(output, hit.fraction, hit.point, hit.normal, hit.depth);
            }
        }
        "sweep" => {
            let gap = input.gap();
            let mode = match input.token() {
                "all" => SweepMode::All,
                "first" => SweepMode::First,
                "first-along-path" => SweepMode::FirstAlongPath,
                other => panic!("unknown sweep mode {other}"),
            };
            let mut answers = Vec::new();
            level
                .sweep(
                    input.shape(),
                    input.vector(),
                    layers,
                    gap,
                    mode,
                    &mut answers,
                )
                .expect("valid sweep");
            for entry in answers {
                let hit = entry.hit;
                primitive(output, entry.id);
                contact(output, hit.fraction, hit.point, hit.normal, hit.depth);
            }
        }
        "height" => {
            if let Some(height) = level
                .ground_height(input.number(), input.number(), layers)
                .expect("valid ground probe")
            {
                number(output, height);
            } else {
                output.push_str(" none");
            }
        }
        other => panic!("unknown fixed query {other}"),
    }
}

fn primitive(output: &mut String, id: PrimitiveId) {
    write!(output, " {}", id.piece).expect("writing to a String");
    if let Some(triangle) = id.triangle {
        write!(output, " {triangle}").expect("writing to a String");
    } else {
        output.push_str(" -");
    }
}

fn contact(output: &mut String, fraction: Number, point: Vector3, normal: Vector3, depth: Number) {
    number(output, fraction);
    vector(output, point);
    vector(output, normal);
    number(output, depth);
}

fn packet(hex: &str) -> Vec<u8> {
    let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty(), "complete source bytes");
    pairs
        .iter()
        .map(|pair| {
            let byte = std::str::from_utf8(pair).expect("ASCII source byte");
            u8::from_str_radix(byte, 16).expect("hex source byte")
        })
        .collect()
}

fn write_packet(output: &mut String, bytes: &[u8]) {
    output.push(' ');
    for byte in bytes {
        write!(output, "{byte:02x}").expect("writing to a String");
    }
}
