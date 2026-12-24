//! The ground a level stands on once its water has cut it, and that water.

use std::sync::Arc;

use super::{
    Terrain,
    survey::Survey,
    water::{Water, WaterAt},
};
use thrum_land::Map;

use crate::{Num, Result, data::schema_hash, vec3};

/// How far from the water its shore reaches, over the ground and up it, in metres.
const SHORE_REACH: f64 = 5.0;
const SHORE_RISE: f64 = 0.7;

/// A terrain with water on it.
pub(crate) struct Flooded {
    /// What the terrain and its water were compiled from.
    key: u128,
    ground: Terrain,
    lattice: Lattice,
    #[cfg(feature = "dev")]
    reports: Vec<super::survey::Report>,
}

/// The water over the heights of the terrain that are near it, and what of it only a picture needs.
#[derive(Default)]
pub(crate) struct Lattice {
    /// The first of the terrain's columns and rows here.
    pub(crate) first: [usize; 2],
    pub(crate) width: usize,
    pub(crate) depth: usize,
    /// The surface over each height, and beside the water the surface next to it. NaN elsewhere.
    pub(crate) level: Vec<f32>,
    #[cfg_attr(
        not(feature = "outdoors"),
        expect(dead_code, reason = "only what draws the water reads it")
    )]
    pub(crate) wet: Vec<bool>,
    /// The current, in x and z.
    pub(crate) flow: Vec<[f32; 2]>,
    /// The slope of the surface, along the current.
    #[cfg_attr(
        not(feature = "outdoors"),
        expect(dead_code, reason = "only what draws the water reads it")
    )]
    pub(crate) slope: Vec<f32>,
    /// The most metres of open water the wind has.
    #[cfg_attr(
        not(feature = "outdoors"),
        expect(dead_code, reason = "only what draws the water reads it")
    )]
    pub(crate) breadth: f32,
    /// How much of the ground there is shore: from 0 to 1 at the water's edge, and more under it.
    pub(crate) shore: Vec<f32>,
}

impl std::fmt::Debug for Flooded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Flooded({:x})", self.key)
    }
}

impl Flooded {
    /// The key of a terrain with this water.
    pub(super) fn key<'w>(terrain: &Terrain, waters: impl Iterator<Item = &'w Water>) -> u128 {
        waters.fold(terrain.id(), |key, water| {
            let mut digest = thrum_core::profile::Digest::default();
            water.write(&mut crate::data::DataWriter::new(&mut digest));
            schema_hash(key, &digest.finish().to_le_bytes())
        })
    }

    pub(super) fn compile<'w>(
        key: u128,
        terrain: &Terrain,
        waters: impl Iterator<Item = &'w Water> + Clone,
    ) -> Result<Self> {
        let survey = Survey::of(terrain, waters)?;
        let heights = survey
            .ground
            .iter()
            .map(|&metres| rounded(metres).0)
            .collect();
        let lattice = Lattice::of(&survey);
        Ok(Self {
            key,
            ground: terrain.flooded(heights, lattice.shores(terrain.size().into())),
            lattice,
            #[cfg(feature = "dev")]
            reports: survey.reports,
        })
    }

    pub(super) const fn is(&self, key: u128) -> bool {
        self.key == key
    }

    /// The name of the ground with this water on it.
    #[cfg_attr(
        not(feature = "outdoors"),
        expect(dead_code, reason = "only what draws the water asks for it")
    )]
    pub(crate) const fn id(&self) -> u128 {
        self.key
    }

    /// The terrain as it is stood on and drawn.
    pub(crate) fn ground(&self) -> &Terrain {
        &self.ground
    }

    #[cfg_attr(
        not(feature = "outdoors"),
        expect(dead_code, reason = "only what draws the water asks for it")
    )]
    pub(crate) fn lattice(&self) -> &Lattice {
        &self.lattice
    }

    #[cfg(feature = "dev")]
    pub(super) fn reports(&self) -> &[super::survey::Report] {
        &self.reports
    }

    /// The water at a place, by the same two triangles of a cell as the ground.
    pub(super) fn water(&self, [x, z]: [Num; 2]) -> Option<WaterAt> {
        let Lattice {
            first,
            width,
            depth,
            ..
        } = self.lattice;
        let origin = self.ground.origin();
        let along = |at: Num, origin: Num, first: usize, count: usize| {
            let cells = (at - origin) / self.ground.cell();
            let whole = cells.floor();
            // Written so that a place that is no number is on dry land. The last height belongs to
            // the cell before it.
            let last = Num::from(first + count) - 1;
            if !(whole >= Num::from(first) && cells <= last) {
                return None;
            }
            let whole = whole.min(last - 1);
            Some((usize::try_from(whole.to_i32()).ok()?, cells - whole))
        };
        if width < 2 || depth < 2 {
            return None;
        }
        let (column, u) = along(x, origin.x, first[0], width)?;
        let (row, v) = along(z, origin.z, first[1], depth)?;
        let whole = self.ground.size().0;
        let heights = self.ground.heights();
        let corner = |dx: usize, dz: usize| Corner {
            ground: Num(heights[(row + dz) * whole + column + dx]),
            water: (row + dz - first[1]) * width + column + dx - first[0],
        };
        // Both triangles share the edge from the lowest x and z to the highest.
        let (middle, parts) = if u >= v {
            (corner(1, 0), [Num::ONE - u, u - v, v])
        } else {
            (corner(0, 1), [Num::ONE - v, v - u, u])
        };
        let corners = [corner(0, 0), middle, corner(1, 1)];
        let mixed = |of: &dyn Fn(&Corner) -> Num| {
            corners
                .iter()
                .zip(parts)
                .fold(Num::ZERO, |sum, (corner, part)| sum + of(corner) * part)
        };
        let height = mixed(&|corner| Num::from(self.lattice.level[corner.water]));
        let depth = height - mixed(&|corner| corner.ground);
        // Beyond the shore there is no level, and what is not a number is not deep.
        if depth.float().is_nan() || depth <= 0 {
            return None;
        }
        let flow = |axis: usize| mixed(&|corner| Num::from(self.lattice.flow[corner.water][axis]));
        Some(WaterAt {
            height,
            depth,
            flow: vec3(flow(0), 0, flow(1)),
        })
    }
}

struct Corner {
    ground: Num,
    water: usize,
}

impl Lattice {
    /// How much of each cell of the whole terrain is shore, as a picture laid over it.
    fn shores(&self, [across, down]: [usize; 2]) -> Map {
        let mut grey = vec![0; (across - 1) * (down - 1)];
        let cells = |of: usize| of.saturating_sub(1);
        for row in 0..cells(self.depth) {
            for column in 0..cells(self.width) {
                let first = row * self.width + column;
                let corners = [first, first + 1, first + self.width, first + self.width + 1];
                let part = corners
                    .map(|at| self.shore[at].min(1.0))
                    .iter()
                    .sum::<f32>()
                    / 4.0;
                let at = (row + self.first[1]) * (across - 1) + column + self.first[0];
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a part is from 0 to 1"
                )]
                {
                    grey[at] = (part * 255.0 + 0.5) as u8;
                }
            }
        }
        let [width, depth] = [across, down].map(|side| u32::try_from(side - 1).unwrap_or(u32::MAX));
        Map::from_grey(width, depth, grey).expect("a terrain is no larger than a picture may be")
    }

    fn of(survey: &Survey) -> Self {
        let around = whole_cells(SHORE_REACH / survey.cell).max(2);
        let mut low = [survey.width, survey.depth];
        let mut high = [0, 0];
        for (index, _) in survey
            .level
            .iter()
            .enumerate()
            .filter(|(_, wet)| wet.is_some())
        {
            let at = [index % survey.width, index / survey.width];
            for axis in 0..2 {
                low[axis] = low[axis].min(at[axis].saturating_sub(around));
                high[axis] = high[axis].max(at[axis] + around + 1);
            }
        }
        if high == [0, 0] {
            return Self::default();
        }
        let high = [high[0].min(survey.width), high[1].min(survey.depth)];
        let [width, depth] = [high[0] - low[0], high[1] - low[1]];
        let index = move |at: usize| (low[1] + at / width) * survey.width + low[0] + at % width;
        let count = width * depth;
        let wet: Vec<bool> = (0..count)
            .map(|at| survey.level[index(at)].is_some_and(|level| level > survey.ground[index(at)]))
            .collect();
        // The surface next to the water goes on under its bank, so that the ground meets it there. It
        // reaches every height of a cell that has water, whichever way the cell is cut in two.
        let level: Vec<Option<f64>> = (0..count)
            .map(|at| {
                let here = index(at);
                let level = survey.level[here].filter(|_| wet[at]).or_else(|| {
                    let levels = survey.around_one(here).filter_map(|beside| {
                        survey.level[beside].filter(|level| *level > survey.ground[beside])
                    });
                    let level = levels.reduce(f64::max)?;
                    Some(survey.bank[here].unwrap_or(level))
                })?;
                Some(if wet[at] {
                    level
                } else {
                    level.min(survey.ground[here] - 0.001)
                })
            })
            .collect();
        let shore = shore(survey, &level, &wet, [width, depth], index);
        let kept = |values: &[f64]| (0..count).map(|at| narrow(values[index(at)])).collect();
        Self {
            first: low,
            width,
            depth,
            level: level
                .into_iter()
                .map(|level| level.map_or(f32::NAN, narrow))
                .collect(),
            wet,
            flow: (0..count)
                .map(|at| survey.flow[index(at)].map(narrow))
                .collect(),
            slope: kept(&survey.slope),
            breadth: narrow(survey.breadth),
            shore,
        }
    }
}

/// How much of the ground is shore: all of it at the water's edge, and less further up and further
/// away. Under water it goes on rising with the depth, so that between two heights the part is 1
/// where the water's edge is.
fn shore(
    survey: &Survey,
    level: &[Option<f64>],
    wet: &[bool],
    [width, depth]: [usize; 2],
    index: impl Fn(usize) -> usize,
) -> Vec<f32> {
    // How far the nearest water is and how high it stands, passed from height to height.
    let mut near: Vec<(f64, f64)> = level
        .iter()
        .map(|level| level.map_or((f64::INFINITY, 0.0), |level| (0.0, level)))
        .collect();
    let steps = [
        (1, 0, 1.0),
        (0, 1, 1.0),
        (1, 1, std::f64::consts::SQRT_2),
        (-1, 1, std::f64::consts::SQRT_2),
    ];
    for forward in [true, false] {
        for turn in 0..width * depth {
            let at = if forward {
                turn
            } else {
                width * depth - 1 - turn
            };
            for (dx, dz, long) in steps {
                let (dx, dz) = if forward { (-dx, -dz) } else { (dx, dz) };
                let beside = (at % width)
                    .checked_add_signed(dx)
                    .filter(|x| *x < width)
                    .zip((at / width).checked_add_signed(dz).filter(|z| *z < depth));
                if let Some((x, z)) = beside {
                    let (far, level) = near[z * width + x];
                    let far = far + long * survey.cell;
                    if far < near[at].0 {
                        near[at] = (far, level);
                    }
                }
            }
        }
    }
    near.into_iter()
        .enumerate()
        .map(|(at, (far, level))| {
            let up = (survey.ground[index(at)] - level) / SHORE_RISE;
            if wet[at] {
                return narrow((1.0 - up).min(4.0));
            }
            // Ground that falls away again behind a bank is dry however low it lies.
            let up = if up < 0.0 { 0.3 } else { up };
            let away = far / SHORE_REACH;
            narrow((1.0 - up).min(1.5 - 1.5 * away).max(0.0))
        })
        .collect()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a survey's numbers are a terrain's size"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}

fn rounded(metres: f64) -> Num {
    Num::from(narrow(metres))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a few cells"
)]
const fn whole_cells(value: f64) -> usize {
    value as usize + 1
}

/// The land of a recipe, taken from an earlier build of the same terrain and water.
pub(super) fn of<'w>(
    terrain: &Terrain,
    waters: impl Iterator<Item = &'w Water> + Clone,
    earlier: Option<&Arc<Flooded>>,
) -> Result<Arc<Flooded>> {
    let key = Flooded::key(terrain, waters.clone());
    match earlier.filter(|land| land.is(key)) {
        // The same ground may have been given another material since.
        Some(land) if land.ground.soils() == terrain.soils() => Ok(Arc::clone(land)),
        _ => Ok(Arc::new(Flooded::compile(key, terrain, waters)?)),
    }
}
