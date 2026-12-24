//! What a cloak costs in one tick and one picture, and the body's pose that it steps on.

use std::hint::black_box;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use glam::{Mat4, Vec3};
use serde_json::{Value, json};
use thrum_animation::{Body, Locomotion, Pose, Published, Support};
use thrum_asset::ProductBytes;
use thrum_asset::animation::{LocomotionSet, Skeleton};
use thrum_core::profile::Number;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use crate::Recording;

/// Times the recorded run is worn. The first warms up.
const RUNS: usize = 12;

/// The best, the middle and the 95th of a hundred of some times, in milliseconds.
fn spread(mut times: Vec<f64>) -> Value {
    times.sort_by(f64::total_cmp);
    let at = |share: usize| times[(times.len() - 1) * share / 100];
    json!({"best": at(0), "median": at(50), "p95": at(95), "samples": times.len()})
}

/// Whole runs are timed too, as a browser's clock is too coarse for one tick.
fn per_tick(runs: &[f64], ticks: usize) -> Value {
    #[expect(clippy::cast_precision_loss, reason = "hundreds of ticks")]
    let each = runs.iter().map(|run| run / ticks as f64).collect();
    spread(each)
}

fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Time a tick of both nets, their frames for a picture, and the pose of a running body, whose
/// skeleton and gaits `person` has: the length of the first in four bytes, then both.
///
/// # Panics
/// `person` is not one that the recorder wrote.
#[must_use]
pub fn costs(person: &[u8]) -> String {
    let recording = Recording::read();
    let ticks = recording.ticks.len();
    let mut rows = Vec::new();
    for (name, net) in ["coarse", "full"].into_iter().zip(&recording.nets) {
        let (mut steps, mut pictures) = (Vec::new(), Vec::new());
        let mut frames = Vec::new();
        for run in 0..RUNS {
            let start = Instant::now();
            let mut last = None;
            recording.wear(net, |tick, cloth| {
                if tick == ticks {
                    last = Some(cloth.clone());
                }
            });
            let took = since(start);
            let last = last.expect("a tick");
            let start = Instant::now();
            for _ in 0..ticks {
                last.frames(&net.0, Number::ONE, &mut frames);
                black_box(&frames);
            }
            if run > 0 {
                steps.push(took);
                pictures.push(since(start));
            }
        }
        rows.push(json!({
            "what": format!("{name} net"),
            "points": net.0.points(),
            "tick_ms": per_tick(&steps, ticks),
            "picture_ms": per_tick(&pictures, ticks),
        }));
    }
    rows.push(json!({"what": "pose at the tick", "tick_ms": pose(person, ticks)}));
    json!(rows).to_string()
}

fn pose(person: &[u8], ticks: usize) -> Value {
    let (long, products) = person.split_first_chunk().expect("a person");
    let (skeleton, gaits) = products.split_at(u32::from_le_bytes(*long) as usize);
    let skeleton = Skeleton::open(ProductBytes::copy_from(skeleton)).expect("a skeleton");
    let set = LocomotionSet::open(ProductBytes::copy_from(gaits)).expect("gaits");
    let gaits = Locomotion::new(Arc::new(set), &skeleton).expect("gaits for it");
    let at = |tick: usize| {
        #[expect(clippy::cast_precision_loss, reason = "hundreds of ticks")]
        let far = tick as f32 / 12.0;
        Published::new(Vec3::new(0.0, 0.0, -far), 0.0).supported(Support::Ground)
    };
    let mut pose = Pose::default();
    let mut runs = Vec::new();
    for run in 0..RUNS {
        let mut body = Body::new(&gaits, 1, Mat4::IDENTITY, 1.0 / 60.0, 0, at(0));
        let mut took = 0.0;
        // A dozen poses of one tick at a time, for the browser's clock.
        for tick in 1..=ticks {
            body.advance(&gaits, at(tick));
            let start = Instant::now();
            for _ in 0..12 {
                body.pose(&gaits, 1.0, &mut pose);
                black_box(&pose);
            }
            took += since(start) / 12.0;
        }
        if run > 0 {
            runs.push(took);
        }
    }
    per_tick(&runs, ticks)
}
