//! Cross-target, bit-for-bit conformance for the 3D collision queries.

mod fixed;
mod index;
mod inputs;
mod movement;
mod seeded;
mod walk;

pub use walk::walk;

use std::fmt::Write;

use thrum_core::profile::Number;
use thrum_sim3d::{Shape, SweepGap, Vector3, depth, distance, overlap, ray, sweep_two};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

enum Query {
    Distance(Shape, Shape),
    Overlap(Shape, Shape),
    Depth(Shape, Shape),
    Ray(Vector3, Vector3, Shape),
    Sweep(SweepGap, Shape, Vector3, Shape, Vector3),
}

impl Query {
    fn write_answer(self, output: &mut String) {
        match self {
            Self::Distance(a, b) => {
                output.push_str(" distance");
                number(output, distance(a, b).expect("valid fixture"));
            }
            Self::Overlap(a, b) => {
                let answer = overlap(a, b).expect("valid fixture");
                write!(output, " overlap {}", u8::from(answer)).expect("writing to a String");
            }
            Self::Depth(a, b) => {
                let answer = depth(a, b).expect("valid fixture");
                output.push_str(" depth");
                number(output, answer.depth);
                vector(output, answer.normal);
            }
            Self::Ray(start, motion, shape) => {
                output.push_str(" ray");
                if let Some(hit) = ray(start, motion, shape).expect("valid fixture") {
                    output.push_str(" hit");
                    number(output, hit.fraction);
                    vector(output, hit.point);
                    vector(output, hit.normal);
                    number(output, hit.depth);
                } else {
                    output.push_str(" miss");
                }
            }
            Self::Sweep(gap, a, motion, b, struck_motion) => {
                output.push_str(" sweep");
                if let Some(hit) =
                    sweep_two(a, motion, b, struck_motion, gap).expect("valid fixture")
                {
                    output.push_str(" hit");
                    number(output, hit.fraction);
                    vector(output, hit.point);
                    vector(output, hit.normal);
                    number(output, hit.depth);
                } else {
                    output.push_str(" miss");
                }
            }
        }
        output.push('\n');
    }
}

fn number(output: &mut String, value: Number) {
    write!(output, " {:08x}", value.to_bits()).expect("writing to a String");
}

fn vector(output: &mut String, value: Vector3) {
    for component in [value.x, value.y, value.z] {
        number(output, component);
    }
}

/// Compare seeded cases by their geometry and motion, independent of their answers.
pub fn seeded_inputs(case: u64) -> impl PartialEq {
    seeded::inputs(case)
}

fn append_seeded(output: &mut String) {
    for case in 0_u64..1_000 {
        let seeded::Inputs {
            a,
            b,
            mover,
            shot,
            motion,
            struck_motion,
        } = seeded::inputs(case);
        let gap = if case.is_multiple_of(2) {
            SweepGap::Tolerance
        } else {
            SweepGap::HalfTolerance
        };
        for (query, operation) in [
            ("distance", Query::Distance(a, b)),
            ("overlap", Query::Overlap(a, b)),
            ("depth", Query::Depth(a, b)),
            ("ray", Query::Ray(shot, motion, b)),
            ("sweep", Query::Sweep(gap, mover, motion, b, struck_motion)),
        ] {
            write!(output, "seeded/{case:04}/{query}").expect("writing to a String");
            operation.write_answer(output);
        }
    }
}

/// Return named vectors with every result word in hexadecimal.
pub fn vector_rows() -> String {
    let mut output = String::new();
    inputs::append_hand_worked(&mut output);
    append_seeded(&mut output);
    index::append_index(&mut output);
    fixed::append_fixed(&mut output);
    movement::append_move(&mut output);
    output
}

/// Execute the vectors inside the browser and return the browser driver's JSON packet.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn vectors() -> String {
    serde_json::to_string(&vector_rows()).expect("a string encodes to JSON")
}
