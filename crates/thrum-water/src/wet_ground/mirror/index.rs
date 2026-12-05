//! Prepares the film's static height order independently of its live stores.
use super::{ADMISSION_ROW, CLASS_TEXELS, HEADER, HOLLOW_START, MirrorFilm};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Supply {
    class: usize,
    hollow: Option<usize>,
    pit: u32,
    reaches: u8,
}

#[derive(Default)]
pub(crate) struct FilmIndex {
    groups: Vec<Group>,
}

struct Group {
    supply: Supply,
    min_slope: f32,
    heights: Vec<(f32, usize, f32)>,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "ground indices are packed exact nonnegative integers; negative hollow labels are tested"
)]
impl FilmIndex {
    pub(crate) fn prepare(film: &MirrorFilm<'_>) -> Self {
        let ground = film.0;
        let [x, z] = ground.origin;
        let step = ground.spacing;
        let canopy = ground.rows[0][1] > 0.0;
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (id, &[bed, label, class, pit]) in ground.cells.iter().enumerate() {
            let slope = film.slope(id);
            let sky = 0.25 + 0.75 * (1.0 + slope * slope).sqrt().recip();
            let reaches = if !canopy {
                if sky < 1.0 { 6 } else { 4 }
            } else if f64::from(ground.rows[1][2]) < step {
                // A smaller canopy grid can contain a gap between the
                // sample points. Keep the candidate and check the ray.
                7
            } else {
                let x = (id % ground.width) as f64 * step + x;
                let z = (id / ground.width) as f64 * step + z;
                let (mut low, mut high) = (1.0_f32, 0.0_f32);
                for u in [0.0_f64, 0.5, 0.999] {
                    for v in [0.0_f64, 0.5, 0.999] {
                        let exposure =
                            sky * film.exposure(u.mul_add(step, x), v.mul_add(step, z), bed);
                        low = low.min(exposure);
                        high = high.max(exposure);
                    }
                }
                u8::from(low < 0.5 && high > 0.0)
                    | (u8::from(low < 1.0 && high > 0.25) << 1)
                    | (u8::from(high > 0.5) << 2)
            };
            if reaches == 0 {
                continue;
            }
            let supply = Supply {
                class: class as usize,
                hollow: (label >= 0.0).then_some(label as usize),
                pit: if label >= 0.0 { pit.to_bits() } else { 0 },
                reaches,
            };
            groups.entry(supply).or_default().push((bed, id, slope));
        }
        let groups = groups
            .into_iter()
            .map(|(supply, mut heights)| {
                heights.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let min_slope = heights
                    .iter()
                    .map(|&(_, _, slope)| slope)
                    .fold(f32::INFINITY, f32::min);
                Group {
                    supply,
                    min_slope,
                    heights,
                }
            })
            .collect();
        Self { groups }
    }

    /// The next eligible receiver above the previous band's upper bound.
    /// Live class stores and held levels select a range in each static run.
    pub(crate) fn next(&self, film: &MirrorFilm<'_>, above: f64) -> Option<(f64, usize)> {
        let rows = film.0.rows;
        let datum = rows[ADMISSION_ROW][3];
        self.groups
            .iter()
            .filter_map(|group| {
                let Group {
                    supply: key,
                    min_slope,
                    heights,
                } = group;
                let first = HEADER + key.class * CLASS_TEXELS;
                let shape = rows[first];
                let appearance = rows[first + 1];
                let [open, _, half, _] = rows[first + 2];
                let quarter = rows[first + 3][0];
                let maximum = [(4, open), (2, half), (1, quarter)]
                    .iter()
                    .filter(|&&(reach, _)| key.reaches & reach != 0)
                    .map(|&(_, store)| store)
                    .fold(0.0, f32::max);
                let admits_slope =
                    |slope: f32| maximum > shape[0] * (slope / shape[1].max(1e-20)).clamp(0.0, 1.0);
                if shape[0] <= 0.0 || !admits_slope(*min_slope) {
                    return None;
                }
                let minimum = key.hollow.map_or(f32::NEG_INFINITY, |label| {
                    let [level, mark, ..] = rows[HOLLOW_START + label];
                    let held = level.max(mark);
                    if held > f32::from_bits(key.pit) - datum {
                        held
                    } else {
                        f32::NEG_INFINITY
                    }
                });
                let start = heights.partition_point(|&(bed, _, _)| {
                    f64::from(bed) <= above || bed - datum < minimum
                });
                let &(bed, id, _) = heights[start..]
                    .iter()
                    .take_while(|&&(bed, _, _)| !(appearance[3] > shape[3] && bed >= appearance[3]))
                    .find(|&&(_, _, slope)| admits_slope(slope))?;
                Some((f64::from(bed), id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    }
}
