//! Prepares the film's static height order independently of its live stores.
use super::{
    ADMISSION_ROW, CLASS_TEXELS, HEADER, HOLLOW_START, MirrorFilm, film_surface, lost_relief,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Supply {
    class: usize,
    hollow: Option<usize>,
    pit: u32,
}

#[derive(Default)]
pub(crate) struct FilmIndex {
    groups: Vec<Group>,
}

struct Group {
    supply: Supply,
    min_slope: f32,
    reaches: Reaches,
    heights: Vec<Receiver>,
}

struct Receiver {
    bed: f32,
    id: usize,
    slope: f32,
    reaches: Reaches,
}

type Reaches = [[f32; 2]; 3];
const EMPTY_REACH: Reaches = [[f32::INFINITY, f32::NEG_INFINITY]; 3];

fn supplied_surface(reaches: Reaches, stores: [f32; 3]) -> f32 {
    reaches
        .into_iter()
        .filter(|&[a, b]| a <= b)
        .flatten()
        .map(|reach| film_surface(stores, reach))
        .fold(0.0, f32::max)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "ground indices are packed exact nonnegative integers; negative hollow labels are tested"
)]
impl FilmIndex {
    pub(crate) fn prepare(film: &MirrorFilm<'_>) -> Self {
        let ground = film.0;
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (id, &[bed, label, class, pit]) in ground.cells.iter().enumerate() {
            let slope = film.slope(id);
            // A change of wind can wet any cell of the spatial product.
            // Its static index must include initially sheltered receivers.
            let reaches = if film.tile_surface(id).is_some() {
                [[0.0, 1.0]; 3]
            } else {
                film.exposure_ranges(id, bed, slope)
            };
            // Zero reach cannot receive film, irrespective of the live stores.
            if !reaches.iter().any(|&[_, high]| high > 0.0) {
                continue;
            }
            let supply = Supply {
                class: class as usize,
                hollow: (label >= 0.0).then_some(label as usize),
                pit: if label >= 0.0 { pit.to_bits() } else { 0 },
            };
            groups.entry(supply).or_default().push(Receiver {
                bed,
                id,
                slope,
                reaches,
            });
        }
        let groups = groups
            .into_iter()
            .map(|(supply, mut heights)| {
                heights.sort_unstable_by(|a, b| a.bed.total_cmp(&b.bed).then(a.id.cmp(&b.id)));
                let mut reaches = EMPTY_REACH;
                let mut min_slope = f32::INFINITY;
                for cell in &heights {
                    min_slope = min_slope.min(cell.slope);
                    for (group, [low, high]) in reaches.iter_mut().zip(cell.reaches) {
                        group[0] = group[0].min(low);
                        group[1] = group[1].max(high);
                    }
                }
                Group {
                    supply,
                    min_slope,
                    reaches,
                    heights,
                }
            })
            .collect();
        Self { groups }
    }

    /// The next *wet* receiver above the previous band's upper bound. A
    /// group's extrema cheaply reject whole runs. Only a cell whose own
    /// interpolated supply exceeds its own relief loss can set a plane.
    pub(crate) fn next(&self, film: &MirrorFilm<'_>, above: f64) -> Option<(f64, usize)> {
        let rows = film.0.rows;
        let datum = rows[ADMISSION_ROW][3];
        self.groups
            .iter()
            .filter_map(|group| {
                let key = group.supply;
                let first = HEADER + key.class * CLASS_TEXELS;
                let shape = rows[first];
                let appearance = rows[first + 1];
                let [open, _, half, _] = rows[first + 2];
                let stores = [rows[first + 3][0], half, open];
                if shape[0] <= 0.0
                    || (rows[0][1] >= 0.0
                        && supplied_surface(group.reaches, stores)
                            <= lost_relief(shape, group.min_slope))
                {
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
                let start = group.heights.partition_point(|cell| {
                    f64::from(cell.bed) <= above || cell.bed - datum < minimum
                });
                let cell = group.heights[start..]
                    .iter()
                    .take_while(|cell| !(appearance[3] > shape[3] && cell.bed >= appearance[3]))
                    .find(|cell| {
                        film.tile_surface(cell.id).map_or_else(
                            || {
                                supplied_surface(cell.reaches, stores)
                                    > lost_relief(shape, cell.slope)
                            },
                            |surface| surface > 0.0,
                        )
                    })?;
                Some((f64::from(cell.bed), cell.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    }
}
