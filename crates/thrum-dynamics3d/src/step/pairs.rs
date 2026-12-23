//! Which shapes come close enough to touch this tick.
use thrum_core::profile::Number as N;
use thrum_sim3d::Vector3;

use super::{BodyEntry, BodyStep, SPECULATIVE, Settings};
use crate::BodyKind;

impl BodyStep {
    /// How far any point of each body can travel this tick.
    pub(super) fn measure_travel(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        self.margins.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let moves = self.waves[rank] != 0 && body.kind() != BodyKind::Static;
            self.margins.push(if moves {
                let reach = body.shape().max_reach_from(body.local_centre());
                (body.linear.length() + body.angular.length() * reach) * settings.tick
            } else {
                N::ZERO
            });
        }
    }

    /// Find the pairs of every body that began to move in `wave`.
    ///
    /// Two bodies can meet when the gap between them is within both their travels. The one that
    /// travels further finds the pair alone, so it looks past its own travel by the most that
    /// any other body going no further covers. Nobody looks further for a fast body's sake.
    pub(super) fn find_pairs(&mut self, bodies: &[BodyEntry], wave: u8) {
        let (mut most, mut next) = (N::ZERO, N::ZERO);
        for &travel in &self.margins {
            next = next.max(travel.min(most));
            most = most.max(travel);
        }
        for rank in 0..self.order.len() {
            if self.waves[rank] != wave {
                continue;
            }
            let body = &bodies[self.order[rank]].body;
            let travel = self.margins[rank];
            let widen = travel + travel.min(next) + SPECULATIVE;
            let widen = Vector3::new(widen, widen, widen);
            for slot in self.part_range(rank) {
                let (min, max) = self.placement.colliders[slot].shape.bounds();
                self.index.visit_bounds(min - widen, max + widen, |found| {
                    let other = self.placement.slot_ranks[found as usize];
                    let finds = match self.waves[other] {
                        0 => true,
                        other_wave if other_wave == wave => {
                            travel > self.margins[other]
                                || (travel == self.margins[other] && rank < other)
                        }
                        // It looked before this body woke, and found it.
                        _ => false,
                    };
                    if other == rank || !finds {
                        return;
                    }
                    let other_body = &bodies[self.order[other]].body;
                    let kinds = (body.kind(), other_body.kind());
                    if body.sensor || other_body.sensor {
                        if kinds != (BodyKind::Static, BodyKind::Static) {
                            self.sensor_pairs.push((rank.min(other), rank.max(other)));
                        }
                    } else if kinds == (BodyKind::Dynamic, BodyKind::Dynamic) {
                        let found = found as usize;
                        self.pairs.push((slot.min(found), slot.max(found)));
                    } else if kinds.0 == BodyKind::Dynamic {
                        self.supports.push((slot, found as usize));
                    } else if kinds.1 == BodyKind::Dynamic {
                        self.supports.push((found as usize, slot));
                    }
                });
            }
        }
        self.pairs.sort_unstable();
        self.supports.sort_unstable();
        self.sensor_pairs.sort_unstable();
        self.sensor_pairs.dedup();
    }
}
