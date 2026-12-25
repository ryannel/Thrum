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
    stands.iter().map(|(id, from)| {
        let to = |axis: usize, forwards: bool| {
            let far = stands
                .iter()
                .filter(|(other, _)| other != id)
                .filter_map(|(other, to)| Some((*other, distance(*from, *to, axis, forwards)?)));
            far.min_by(|(_, a), (_, b)| {
                a[0].total_cmp(&b[0])
                    .then(a[1].total_cmp(&b[1]))
                    .then(a[2].total_cmp(&b[2]))
            })
            .map(|(other, _)| other)
        };
        (*id, [to(0, false), to(0, true), to(1, false), to(1, true)])
    })
}

/// How far one box is from another along an axis, or none if it is not that way: whether it is
/// aside, how far on, and how far its middle is off the line.
fn distance(from: [f64; 4], to: [f64; 4], axis: usize, forwards: bool) -> Option<[f64; 3]> {
    let cross = 1 - axis;
    let end = |rect: [f64; 4], axis: usize| rect[axis] + rect[axis + 2];
    let gap = if forwards {
        to[axis] - end(from, axis)
    } else {
        from[axis] - end(to, axis)
    };
    // Boxes that touch or round over each other by a pixel are still one after the other.
    if gap < -2.0 {
        return None;
    }
    let gap = gap.max(0.0);
    let shared = end(from, cross).min(end(to, cross)) - from[cross].max(to[cross]);
    let middle = |rect: [f64; 4]| rect[cross] + rect[cross + 2] / 2.0;
    let off = (middle(to) - middle(from)).abs();
    Some(if shared > 1.0 {
        [0.0, gap, off]
    } else {
        // How far it is past the side counts for more than how far on it is.
        [1.0, 2.0_f64.mul_add(-shared, gap), off]
    })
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
