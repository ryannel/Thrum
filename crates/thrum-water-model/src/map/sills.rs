//! Minimum spill elevation connecting each centre to a moving lake's seed.
//! The least maximum edge cost on a path is its lowest flood level.
//! The bed owns both edge and saddle tests, including their strict boundary.
use super::{Arc, Bed, Body, BodyKind};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq)]
struct Entry {
    level: f64,
    index: usize,
}

// Heights are finite. The lowest barrier comes out first.
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .level
            .partial_cmp(&self.level)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.index.cmp(&other.index))
    }
}

pub(super) fn prepare(bed: &Bed, bodies: &[Arc<Body>], body: &Body) -> Option<Arc<[f64]>> {
    let BodyKind::Basin { seed } = body.kind else {
        return None;
    };
    if body.stage.min >= body.stage.max {
        return None;
    }
    let centres = bed.weights(seed)?;
    let limit = body.level + body.stage.max;
    let mut barriers = vec![f64::INFINITY; bed.heights.len()];
    let mut queue = BinaryHeap::new();
    let mut blocked = vec![false; bed.heights.len()];
    for item in bodies {
        if let BodyKind::Chart(chart) = &item.kind {
            for (at, &inside) in blocked.iter_mut().zip(&chart.footprint) {
                *at |= inside;
            }
        }
    }
    for (index, _) in centres {
        let level = bed.wet_threshold(index, centres);
        if !blocked[index] && level < limit {
            barriers[index] = level;
            queue.push(Entry { level, index });
        }
    }
    while let Some(Entry { level, index }) = queue.pop() {
        if level > barriers[index] {
            continue;
        }
        for next in bed.adjacent(index) {
            if blocked[next] || barriers[next] <= level || bed.heights[next] >= limit {
                continue;
            }
            let edge = bed.wet_threshold(index, bed.connection(index, next));
            let cost = edge.max(level);
            if cost < limit && cost < barriers[next] {
                barriers[next] = cost;
                queue.push(Entry {
                    level: cost,
                    index: next,
                });
            }
        }
    }
    Some(barriers.into())
}

#[cfg(test)]
mod tests {
    use crate::{Bed, Body, BodyKind, Map, Profile, Stage};

    #[test]
    fn connecting_sills_match_a_new_flood_including_exact_saddle_levels() {
        let mut state = 0xcafe_u32;
        for seed in [[3.0, 3.0], [3.25, 3.625]] {
            let terrain = (0..17 * 17)
                .map(|i| {
                    let (x, z) = (i % 17, i / 17);
                    if x == 0 || z == 0 || x == 16 || z == 16 {
                        return 9.0;
                    }
                    if (3..=4).contains(&x) && (3..=4).contains(&z) {
                        return -4.0;
                    }
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    f64::from(state >> 28) * 0.25 - 1.5
                })
                .collect();
            let lake = Body {
                name: "spill".into(),
                kind: BodyKind::Basin { seed },
                level: 0.0,
                fetch: 1.0,
                gains: [1.0; 4],
                stage: Stage {
                    min: -2.0,
                    max: 2.5,
                    value: 0.0,
                },
            };
            let prepared = Map::prepare(
                Bed::new([0.0; 2], 1.0, [17, 17], terrain).unwrap(),
                vec![lake],
                Profile {
                    margin_height: 1.0,
                    swash_ratio: 0.5,
                },
            )
            .unwrap();
            let mut reference = prepared.clone();
            reference.sills.fill(None);
            let mut thresholds: Vec<_> = prepared
                .basin_sills(0)
                .unwrap()
                .iter()
                .copied()
                .filter(|s| (-2.0..2.5).contains(s))
                .collect();
            thresholds.extend((-8..=9).map(|i| f64::from(i) * 0.25));
            thresholds.sort_by(f64::total_cmp);
            thresholds.dedup_by_key(|s| s.to_bits());
            assert!(thresholds.iter().any(|x| (4.0 * x).fract().abs() > 1e-6));
            for h in thresholds {
                for stage in [h.next_down(), h, h.next_up()] {
                    assert_eq!(
                        prepared.still_fill(0, stage),
                        reference.still_fill(0, stage),
                        "seed {seed:?} at {stage}"
                    );
                }
            }
        }
    }
}
