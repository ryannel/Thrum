//! Where the focus goes from one control: left, right, up and down, to the one an eye would go to.

use super::Band;

/// A control and the box it stands in.
type Stand = (u64, [f64; 4]);

/// Put each control where it would stand if nothing scrolled: a list shows a part of itself, and what
/// is under the list is under all of it.
pub(super) fn unscroll(stands: &mut [Stand], bands: &[Band]) {
    for band in bands {
        let [left, top, wide, high] = band.view;
        let inside = |id: u64| band.rows.iter().any(|(row, _)| *row == id);
        for (id, [x, y, width, _]) in stands.iter_mut() {
            if inside(*id) {
                *y += band.at;
            } else if *y >= top + high - 1.0 && *x < left + wide && left < *x + *width {
                *y += band.most;
            }
        }
    }
}

/// The nearest control each way from each. One right across from it comes before one that is nearer
/// but aside.
pub(super) fn between(stands: &[Stand]) -> impl Iterator<Item = (u64, [Option<u64>; 4])> {
    // The nearest along the way comes first, so that in a list of a thousand each asks only those
    // beside it.
    let ways = [(0, false), (0, true), (1, false), (1, true)].map(|(axis, forwards)| {
        let mut along: Vec<&Stand> = stands.iter().collect();
        along.sort_by(|(_, a), (_, b)| {
            if forwards {
                a[axis].total_cmp(&b[axis])
            } else {
                end(*b, axis).total_cmp(&end(*a, axis))
            }
        });
        (axis, forwards, along)
    });
    stands.iter().map(move |(id, from)| {
        let to = ways.each_ref().map(|(axis, forwards, along)| {
            let apart = |to: [f64; 4]| gap(*from, to, *axis, *forwards);
            // Boxes that touch or round over each other by a pixel are still one after the other.
            let first = along.partition_point(|(_, to)| apart(*to) < -2.0);
            let mut nearest: Option<([f64; 3], u64)> = None;
            for (other, to) in along[first..].iter().filter(|(other, _)| other != id) {
                let gap = apart(*to).max(0.0);
                if nearest.is_some_and(|([aside, least, _], _)| aside < 1.0 && gap > least) {
                    break;
                }
                let far = distance(*from, *to, *axis, gap);
                if nearest.is_none_or(|(least, _)| far < least) {
                    nearest = Some((far, *other));
                }
            }
            nearest.map(|(_, other)| other)
        });
        (*id, to)
    })
}

fn end(rect: [f64; 4], axis: usize) -> f64 {
    rect[axis] + rect[axis + 2]
}

/// How far on along an axis one box begins after another. It is below nothing where it is not that
/// way.
fn gap(from: [f64; 4], to: [f64; 4], axis: usize, forwards: bool) -> f64 {
    if forwards {
        to[axis] - end(from, axis)
    } else {
        from[axis] - end(to, axis)
    }
}

/// How far one box is from another along an axis, with this much between them: whether it is aside,
/// how far on, and how far its middle is off the line.
fn distance(from: [f64; 4], to: [f64; 4], axis: usize, gap: f64) -> [f64; 3] {
    let cross = 1 - axis;
    let shared = end(from, cross).min(end(to, cross)) - from[cross].max(to[cross]);
    let middle = |rect: [f64; 4]| rect[cross] + rect[cross + 2] / 2.0;
    let off = (middle(to) - middle(from)).abs();
    if shared > 1.0 {
        [0.0, gap, off]
    } else {
        // How far it is past the side counts for more than how far on it is.
        [1.0, 2.0_f64.mul_add(-shared, gap), off]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ways(stands: &[Stand], id: u64) -> [Option<u64>; 4] {
        let mut all = between(stands);
        all.find(|(of, _)| *of == id).expect("the control").1
    }

    #[test]
    fn a_grid_goes_to_the_cell_beside_and_a_wide_row_to_the_nearest() {
        let cell = |at: u64| {
            let [x, y] = [at % 4, at / 4].map(|side| f64::from(u32::try_from(side).unwrap_or(0)));
            (at, [x * 60.0, y * 60.0, 52.0, 52.0])
        };
        let mut stands: Vec<Stand> = (0..12).map(cell).collect();
        stands.push((20, [0.0, 190.0, 110.0, 44.0]));
        stands.push((21, [120.0, 190.0, 110.0, 44.0]));
        assert_eq!(ways(&stands, 5), [Some(4), Some(6), Some(1), Some(9)]);
        assert_eq!(ways(&stands, 0), [None, Some(1), None, Some(4)]);
        assert_eq!(ways(&stands, 8)[3], Some(20));
        assert_eq!(ways(&stands, 11)[3], Some(21));
        assert_eq!(ways(&stands, 21), [Some(20), None, Some(10), None]);
    }

    #[test]
    fn the_nearest_is_the_one_that_asking_all_of_them_finds() {
        let mut seed = 7_u32;
        let mut next = |most: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from((seed >> 16) % most)
        };
        let stands: Vec<Stand> = (0..60)
            .map(|id| (id, [next(900), next(600), 20.0 + next(90), 20.0 + next(40)]))
            .collect();
        for (id, from) in &stands {
            let found = ways(&stands, *id);
            for (way, found) in found.into_iter().enumerate() {
                let (axis, forwards) = (way / 2, way % 2 == 1);
                let far = |to: [f64; 4]| {
                    let gap = gap(*from, to, axis, forwards);
                    (gap >= -2.0).then(|| distance(*from, to, axis, gap.max(0.0)))
                };
                let others = stands.iter().filter(|(other, _)| other != id);
                let least = others
                    .filter_map(|(_, to)| far(*to))
                    .reduce(|a, b| if b < a { b } else { a });
                let place = |id| stands.iter().find(|(other, _)| *other == id).expect("it").1;
                assert_eq!(found.and_then(|id| far(place(id))), least, "{id} {way}");
            }
        }
    }

    #[test]
    fn every_control_can_be_reached_from_every_other() {
        // A menu with a list, a detail beside it and buttons at its foot.
        let mut stands: Vec<Stand> = (0_u32..9)
            .map(|at| (u64::from(at), [0.0, 40.0 * f64::from(at), 200.0, 36.0]))
            .collect();
        stands.extend([
            (10, [220.0, 100.0, 180.0, 50.0]),
            (11, [220.0, 380.0, 80.0, 40.0]),
            (12, [320.0, 380.0, 80.0, 40.0]),
        ]);
        for (start, _) in &stands {
            let mut seen = vec![*start];
            let mut at = 0;
            while at < seen.len() {
                for next in ways(&stands, seen[at]).into_iter().flatten() {
                    if !seen.contains(&next) {
                        seen.push(next);
                    }
                }
                at += 1;
            }
            assert_eq!(seen.len(), stands.len(), "from {start}: {seen:?}");
        }
    }
}
