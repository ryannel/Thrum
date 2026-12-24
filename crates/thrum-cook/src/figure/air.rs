//! The clips of a body off the ground: leaving it, falling, landing and climbing.
//!
//! The game moves the body, so a clip that rises or climbs by itself is played at the height of a
//! standing one. A jump starts at the moment the rules leave the ground, and so the crouch before it
//! is cut off; a landing starts as the feet touch down.

use std::cmp::Ordering;

use glam::Vec3;
use thrum_asset::animation::JointTransform;

use super::{Use, Used, globals, raise, step, step::Points, step::Way};
use crate::locomotion::{Skeleton, SourceActivity};

/// Feet this near the floor touch it, as a share of the leg's length.
const TOUCH: f32 = 0.05;
/// A clip played once keeps this many frames at least.
const LEAST: usize = 3;

/// The names that a body asks for these by.
pub(super) const NAMES: [(fn(Use) -> bool, &str, &str); 4] = [
    (|kind| matches!(kind, Use::Jump), "jump", "once"),
    (|kind| matches!(kind, Use::Fall), "fall", "loop"),
    (|kind| matches!(kind, Use::Land), "land", "once"),
    (|kind| matches!(kind, Use::Climb), "climb", "climb"),
];

/// What a set has of them.
pub(super) fn activities(used: &[Used<'_, '_>]) -> Vec<SourceActivity> {
    let clip = |wanted: fn(Use) -> bool| {
        let clip = used.iter().find(|used| wanted(used.kind));
        clip.map(Used::name)
    };
    let falls = clip(NAMES[1].0);
    NAMES
        .iter()
        .filter_map(|(wanted, name, play)| {
            Some(SourceActivity {
                name: (*name).to_owned(),
                clip: clip(*wanted)?,
                play: (*play).to_owned(),
                then: falls.clone().filter(|_| *name == "jump"),
            })
        })
        .collect()
}

/// Bring each clip of the air to where the body is and to the part of it that is played.
pub(super) fn fit(
    skeleton: &Skeleton,
    legs: &[[usize; 3]],
    leg: f32,
    points: &impl Fn(&[Vec<JointTransform>]) -> Vec<Vec<Points>>,
    used: &mut [Used<'_, '_>],
) {
    let hips = |frame: &Vec<JointTransform>| {
        let global = globals(&skeleton.joints, frame);
        let tops: Vec3 = legs
            .iter()
            .map(|leg| global[leg[0]].w_axis.truncate())
            .sum();
        tops.y / legs.len() as f32
    };
    let idle = used.iter().find(|used| used.kind == Use::Idle);
    let Some((stood, floor)) = idle.map(|idle| {
        let low = lowest(&points(&idle.frames)).fold(f32::INFINITY, f32::min);
        (hips(&idle.frames[0]), low)
    }) else {
        return;
    };
    for used in used {
        match used.kind {
            Use::Jump | Use::Land => {
                let heights: Vec<f32> = lowest(&points(&used.frames)).collect();
                let count = heights.len();
                let on = |height: &f32| *height < floor + TOUCH * leg;
                let first = if used.kind == Use::Jump {
                    // After the last frame on the ground, unless it never leaves it or comes back.
                    let left = heights.iter().position(|height| !on(height));
                    left.or_else(|| fastest(&used.frames, &hips))
                } else {
                    heights.iter().position(on)
                };
                let first = first.unwrap_or(0).min(count.saturating_sub(LEAST));
                used.frames.drain(..first);
            }
            Use::Climb => climb(skeleton, legs, &hips, used),
            _ => {}
        }
        if matches!(used.kind, Use::Jump | Use::Fall | Use::Land) {
            let over: Vec<f32> = used
                .frames
                .iter()
                .map(|frame| (stood - hips(frame)).min(0.0))
                .collect();
            raise(skeleton, legs[0][0], &mut used.frames, |frame| over[frame]);
            let way = if used.once() { Way::Once } else { Way::Still };
            if let Ok(step) = step::find(&points(&used.frames), way, used.dt, leg) {
                used.step = step;
            }
        }
    }
}

/// The lowest point of the feet in each frame.
fn lowest(points: &[Vec<Points>]) -> impl Iterator<Item = f32> + '_ {
    points.iter().map(|feet| {
        let heights = feet.iter().flatten().map(|at| at.y);
        heights.fold(f32::INFINITY, f32::min)
    })
}

/// The frame in which the hips rise fastest: a jump's clip that keeps its feet down has left the
/// ground about then.
fn fastest(
    frames: &[Vec<JointTransform>],
    hips: &impl Fn(&Vec<JointTransform>) -> f32,
) -> Option<usize> {
    let heights: Vec<f32> = frames.iter().map(hips).collect();
    let rise = |frame: usize| heights[frame + 1] - heights[frame];
    let most = |a: &usize, b: &usize| rise(*a).partial_cmp(&rise(*b)).unwrap_or(Ordering::Equal);
    let best = (0..heights.len().saturating_sub(1)).max_by(most)?;
    (rise(best) > 1e-3).then_some(best)
}

/// Keep a climb's clip at one height, and find how far one cycle climbs: by its own way up, or by
/// how fast its feet go down while they bear the body.
fn climb(
    skeleton: &Skeleton,
    legs: &[[usize; 3]],
    hips: &impl Fn(&Vec<JointTransform>) -> f32,
    used: &mut Used<'_, '_>,
) {
    let count = used.frames.len();
    let gone = hips(&used.frames[count - 1]) - hips(&used.frames[0]);
    let whole = gone / (count.max(2) - 1) as f32 * count as f32;
    let length = |leg: &[usize; 3]| {
        let global = globals(&skeleton.joints, &used.frames[0]);
        let place = |joint: usize| global[joint].w_axis.truncate();
        place(leg[0]).distance(place(leg[1])) + place(leg[1]).distance(place(leg[2]))
    };
    let reach = legs.iter().map(length).fold(0.0, f32::max);
    if whole > 0.2 * reach {
        raise(skeleton, legs[0][0], &mut used.frames, |frame| {
            -whole * frame as f32 / count as f32
        });
        used.step.cover = whole;
        return;
    }
    let heights: Vec<Vec<f32>> = used
        .frames
        .iter()
        .map(|frame| {
            let global = globals(&skeleton.joints, frame);
            legs.iter().map(|leg| global[leg[2]].w_axis.y).collect()
        })
        .collect();
    let mut falls = Vec::new();
    for leg in 0..legs.len() {
        for frame in 0..count {
            let fall = heights[frame][leg] - heights[(frame + 1) % count][leg];
            if fall > 1e-4 * reach {
                falls.push(fall);
            }
        }
    }
    falls.sort_by(f32::total_cmp);
    let fall = falls.get(falls.len() / 2).copied().unwrap_or(0.0);
    // One that hangs still is climbed by a leg's length at a time.
    let cover = fall * count as f32;
    used.step.cover = if cover > 0.05 * reach { cover } else { reach };
}
