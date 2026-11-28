use std::fmt::Write;

use thrum_core::profile::Number;
use thrum_sim3d::{Collider, ColliderIndex, RayMode, SweepMode, Vector3};

use crate::{inputs::Inputs, number, vector};

const INDEX_INPUTS: &str = include_str!("../tests/fixtures/index-inputs.txt");

pub(crate) fn append_index(output: &mut String) {
    let mut colliders = Vec::new();
    let mut index = ColliderIndex::default();
    let mut frame = "";
    let mut built = false;
    for row in INDEX_INPUTS.lines() {
        let mut input = Inputs(row.split_ascii_whitespace());
        let id = input.token();
        let (_, scene) = id.split_once('/').expect("index vector namespace");
        let (scene, _) = scene.split_once('/').expect("index scene name");
        if scene != frame {
            colliders.clear();
            frame = scene;
            built = false;
        }
        let query = input.token();
        if query == "collider" {
            assert!(!built, "colliders appear before queries in {scene}");
            colliders.push(Collider {
                slot: input.token().parse().expect("collider slot"),
                shape: input.shape(),
            });
        } else {
            if !built {
                index.build(&colliders).expect("valid index fixture");
                built = true;
            }
            write!(output, "{id} {query}").expect("writing to a String");
            answer(output, &index, query, &mut input);
            output.push('\n');
        }
        assert!(input.0.next().is_none(), "trailing input: {row}");
    }
}

fn answer(output: &mut String, index: &ColliderIndex, query: &str, input: &mut Inputs<'_>) {
    match query {
        "nearest" | "overlap" => {
            let mut answers = Vec::new();
            if query == "nearest" {
                let k = input.token().parse().expect("nearest limit");
                index
                    .nearest(input.vector(), input.number(), k, None, &mut answers)
                    .expect("valid nearest vector");
            } else {
                index
                    .overlap(input.shape(), None, &mut answers)
                    .expect("valid overlap vector");
            }
            for neighbor in answers {
                write!(output, " {}", neighbor.slot).expect("writing to a String");
                number(output, neighbor.distance_squared);
            }
        }
        "ray" => {
            let mode = match input.token() {
                "all" => RayMode::All,
                "first" => RayMode::First,
                other => panic!("unknown ray mode {other}"),
            };
            let mut answers = Vec::new();
            index
                .ray(input.vector(), input.vector(), mode, None, &mut answers)
                .expect("valid ray vector");
            for answer in answers {
                let hit = answer.hit;
                contact(
                    output,
                    answer.slot,
                    hit.fraction,
                    hit.point,
                    hit.normal,
                    hit.depth,
                );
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
            index
                .sweep(input.shape(), input.vector(), gap, mode, None, &mut answers)
                .expect("valid sweep vector");
            for answer in answers {
                let hit = answer.hit;
                contact(
                    output,
                    answer.slot,
                    hit.fraction,
                    hit.point,
                    hit.normal,
                    hit.depth,
                );
            }
        }
        other => panic!("unknown index query {other}"),
    }
}

fn contact(
    output: &mut String,
    slot: u32,
    fraction: Number,
    point: Vector3,
    normal: Vector3,
    depth: Number,
) {
    write!(output, " {slot}").expect("writing to a String");
    number(output, fraction);
    vector(output, point);
    vector(output, normal);
    number(output, depth);
}
