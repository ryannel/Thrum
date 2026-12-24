//! What a batch of plants tells the Sun's maps: how far the wind has swayed it, and whether it
//! still casts with the same plants at the same level of detail.

use std::cell::Cell;

use thrum_render::contribution::{CasterChanges, ShadowBounds};

use super::History;
use crate::foliage::{Cover, MAX_DISPLACEMENT_PER_MPS, wind_displacement_bound};

/// How fast a leaf moves for each metre per second of wind, as a root mean square over the waves
/// of `wind.wgsl`.
const SWAY_PER_WIND: f32 = 0.055;

/// The plants of a batch as one picture cast them.
#[derive(Clone, Copy)]
struct Stand {
    sway: History,
    plants: u64,
    bounds: ShadowBounds,
}

#[derive(Default)]
pub(super) struct Casts {
    now: Cell<Option<Stand>>,
    /// As the last submitted picture had them.
    before: Cell<Option<Stand>>,
    /// The camera did not come here from where the last picture stood.
    cut: Cell<bool>,
}

impl Casts {
    pub(super) fn stage(
        &self,
        sway: History,
        plants: u64,
        bounds: Option<ShadowBounds>,
        cut: bool,
    ) {
        self.cut.set(cut);
        self.now.set(bounds.map(|bounds| Stand {
            sway,
            plants,
            bounds,
        }));
    }

    pub(super) fn changes(&self, changes: &mut CasterChanges) {
        match (self.before.get(), self.now.get()) {
            (Some(before), Some(now)) => {
                let bounds = before.bounds.union(now.bounds);
                if before.plants != now.plants {
                    if self.cut.get() {
                        changes.replaced(bounds);
                    } else {
                        changes.other_detail(bounds);
                    }
                }
                changes.swayed(bounds, swayed(before.sway, now.sway));
            }
            (Some(only), None) | (None, Some(only)) => changes.replaced(only.bounds),
            (None, None) => {}
        }
    }

    pub(super) fn submitted(&self) {
        self.before.set(self.now.get());
    }
}

/// How far a leaf moved between two moments, in metres.
fn swayed(before: History, now: History) -> f32 {
    let [x, z, then] = before.value;
    let [now_x, now_z, seconds] = now.value;
    if before.value.map(f32::to_bits) == now.value.map(f32::to_bits) {
        return 0.0;
    }
    let farthest =
        2.0 * wind_displacement_bound([x, z]).max(wind_displacement_bound([now_x, now_z]));
    if !now.same_timeline(before) {
        return farthest;
    }
    // A wind that turns or rises bends a plant by its share of the whole displacement.
    let turned = (now_x - x).hypot(now_z - z) * MAX_DISPLACEMENT_PER_MPS;
    let speed = now_x.hypot(now_z) * SWAY_PER_WIND;
    (speed * (seconds - then).abs() + turned).min(farthest)
}

/// Add one plant to a sum that tells one set of casters from another, whatever their order.
pub(super) fn plant_mark(index: u32, cover: Cover, kind: u32) -> u64 {
    [
        index,
        cover.lo.to_bits(),
        cover.hi.to_bits(),
        cover.sink.to_bits(),
        kind,
    ]
    .into_iter()
    .fold(0xcbf2_9ce4_8422_2325, |mark, word| {
        (mark ^ u64::from(word)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use thrum_render::contribution::EffectTime;

    fn at(tick: u64, wind: [f32; 2]) -> History {
        let clock = EffectTime {
            epoch: 1,
            timeline: 1,
            tick,
            tick_duration: Duration::from_millis(16),
            alpha: 1.0,
            display_phase: 1.0,
            capture: false,
        };
        History::new(clock, wind)
    }

    #[test]
    fn plants_sway_by_the_time_that_passes_and_rest_in_still_air() {
        let wind = [3.0, 4.0];
        let a_tick = swayed(at(10, wind), at(11, wind));
        assert!(
            (a_tick - 0.016 * 5.0 * SWAY_PER_WIND).abs() < 1e-5,
            "{a_tick}"
        );
        assert_eq!(swayed(at(10, wind), at(10, wind)), 0.0, "a held moment");
        assert_eq!(swayed(at(10, [0.0; 2]), at(99, [0.0; 2])), 0.0);
        let later = swayed(at(10, wind), at(10_000, wind));
        assert!(later <= 2.0 * wind_displacement_bound(wind));
        assert!(
            swayed(at(10, wind), at(10, [4.0, 3.0])) > 0.05,
            "a wind that turns"
        );
    }

    #[test]
    fn plants_leave_the_same_mark_in_any_order() {
        let sum = |plants: [u32; 3]| {
            plants.into_iter().fold(0_u64, |sum, i| {
                sum.wrapping_add(plant_mark(i, Cover::WHOLE, 0))
            })
        };
        assert_eq!(sum([4, 9, 2]), sum([2, 4, 9]));
        assert_ne!(sum([4, 9, 2]), sum([4, 9, 3]));
        let sunk = Cover {
            sink: 0.5,
            ..Cover::WHOLE
        };
        assert_ne!(plant_mark(4, sunk, 0), plant_mark(4, Cover::WHOLE, 0));
    }
}
