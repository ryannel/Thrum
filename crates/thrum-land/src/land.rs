//! Heights, a tile at a time.

use std::{
    fmt,
    sync::{Arc, OnceLock},
};

use thrum_core::profile::Number;

use crate::{
    TILE_CELLS, TILE_SIDE, index, n,
    soil::{Mix, SOILS, Soil, Spot},
    spread::spread,
};

/// A function that gives the height of the ground at a point, from its x and z. It must give the same
/// answer to the same question for ever.
pub type HeightRule = Box<dyn Fn(Number, Number) -> Number + Send + Sync>;

/// Where a land's heights come from.
pub enum Heights {
    /// Every height, with x varying fastest: one more than there are cells along each side.
    Grid(Arc<[Number]>),
    /// A function, asked where somebody needs an answer.
    Rule(HeightRule),
}

/// The heights of 64 by 64 cells, with both edges.
pub struct Tile {
    heights: Vec<Number>,
    /// The lowest and the highest height in it.
    range: [Number; 2],
}

impl Tile {
    /// Heights row by row, [`TILE_SIDE`] a side, with x varying fastest.
    #[must_use]
    pub fn heights(&self) -> &[Number] {
        &self.heights
    }

    /// The lowest and the highest height in it.
    pub const fn range(&self) -> [Number; 2] {
        self.range
    }
}

/// What is wrong with a function of heights, found when it was asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// A height that is not a number, or lies outside the world.
    Height {
        /// Where it was asked, along x and z.
        at: [Number; 2],
        /// What it answered.
        height: Number,
    },
    /// Two answers to one question.
    TwoAnswers {
        /// Where it was asked, along x and z.
        at: [Number; 2],
        /// What it answered.
        heights: [Number; 2],
    },
}

/// Ground: a grid of heights, and the soils that lie on it.
pub struct Land {
    /// Cells along x and along z.
    cells: [i32; 2],
    /// The side of a cell in metres.
    cell: Number,
    /// Where the first height stands, along x and z.
    origin: [Number; 2],
    heights: Heights,
    soils: Vec<Soil>,
    /// A rule's tiles, made when first asked for. Every one is the same whoever makes it.
    tiles: Vec<OnceLock<Tile>>,
    fault: OnceLock<Fault>,
}

/// Heights a world can hold, either way from zero.
const HIGHEST: Number = Number::literal(32_768.0);

impl Land {
    /// Ground of `cells` along x and z, each `cell` metres wide, whose first height stands at
    /// `origin`. The first of `soils` lies everywhere, and each later one over those before it.
    ///
    /// `None` when there are no cells, a grid has the wrong number of heights, or there are more
    /// soils than 128.
    #[must_use]
    pub fn new(
        cells: [i32; 2],
        cell: Number,
        origin: [Number; 2],
        heights: Heights,
        soils: Vec<Soil>,
    ) -> Option<Self> {
        let sound = cells.iter().all(|&side| (1..=1 << 14).contains(&side))
            && cell > Number::ZERO
            && soils.len() <= SOILS
            && match &heights {
                Heights::Grid(grid) => grid.len() == index(cells[0] + 1) * index(cells[1] + 1),
                Heights::Rule(_) => true,
            };
        if !sound {
            return None;
        }
        let tiles = match heights {
            Heights::Grid(_) => 0,
            Heights::Rule(_) => {
                let [wide, deep] = cells.map(|side| side.div_euclid(TILE_CELLS) + 1);
                index(wide) * index(deep)
            }
        };
        Some(Self {
            cells,
            cell,
            origin,
            heights,
            soils,
            tiles: (0..tiles).map(|_| OnceLock::new()).collect(),
            fault: OnceLock::new(),
        })
    }

    /// Cells along x and along z.
    #[must_use]
    pub const fn cells(&self) -> [i32; 2] {
        self.cells
    }

    /// The side of a cell in metres.
    pub const fn cell(&self) -> Number {
        self.cell
    }

    /// Where the first height stands, along x and z.
    pub const fn origin(&self) -> [Number; 2] {
        self.origin
    }

    /// The soils, the lowest first.
    #[must_use]
    pub fn soils(&self) -> &[Soil] {
        &self.soils
    }

    /// The first thing found wrong with the function of heights. Where it gave no height, the ground
    /// is level at zero.
    #[must_use]
    pub fn fault(&self) -> Option<Fault> {
        self.fault.get().copied()
    }

    /// Where a height stands, along x and z.
    pub fn place(&self, [x, z]: [i32; 2]) -> [Number; 2] {
        [
            self.origin[0] + self.cell * n(x),
            self.origin[1] + self.cell * n(z),
        ]
    }

    pub(crate) const fn heights(&self) -> &Heights {
        &self.heights
    }

    /// Whether its heights come from a function, a tile at a time.
    pub(crate) const fn by_tiles(&self) -> bool {
        matches!(self.heights, Heights::Rule(_))
    }

    fn ask(&self, rule: &HeightRule, x: i32, z: i32) -> Number {
        let at = self.place([x, z]);
        let height = rule(at[0], at[1]);
        // No comparison with a height that is not a number holds.
        if height >= -HIGHEST && height <= HIGHEST {
            return height;
        }
        self.found(Fault::Height { at, height });
        Number::ZERO
    }

    fn found(&self, fault: Fault) {
        // The first fault is the one told.
        let _known = self.fault.set(fault);
    }

    /// The tile that holds a cell, for a land from a function. Past an edge, the edge goes on.
    ///
    /// # Panics
    /// Panics for a land from a grid, which has no tiles.
    pub fn tile(&self, x: i32, z: i32) -> &Tile {
        let Heights::Rule(rule) = &self.heights else {
            unreachable!("a grid is read whole");
        };
        let wide = self.cells[0].div_euclid(TILE_CELLS) + 1;
        let slot = index(z) * index(wide) + index(x);
        self.tiles[slot].get_or_init(|| {
            let make = || -> Vec<Number> {
                (0..TILE_SIDE)
                    .flat_map(|row| (0..TILE_SIDE).map(move |column| (column, row)))
                    .map(|(column, row)| {
                        let x = (x * TILE_CELLS + column).min(self.cells[0]);
                        let z = (z * TILE_CELLS + row).min(self.cells[1]);
                        self.ask(rule, x, z)
                    })
                    .collect()
            };
            let heights = make();
            // A development build asks one tile in sixteen twice.
            if cfg!(debug_assertions) && slot % 16 == 5 {
                let again = make();
                let differs = |(a, b): (&Number, &Number)| a.to_bits() != b.to_bits();
                if let Some(at) = heights.iter().zip(&again).position(differs) {
                    let side = index(TILE_SIDE);
                    let along = |at: usize| i32::try_from(at).unwrap_or(0);
                    self.found(Fault::TwoAnswers {
                        at: self.place([
                            x * TILE_CELLS + along(at % side),
                            z * TILE_CELLS + along(at / side),
                        ]),
                        heights: [heights[at], again[at]],
                    });
                }
            }
            let first = [heights[0]; 2];
            let range = heights.iter().fold(first, |[low, high], &height| {
                [low.min(height), high.max(height)]
            });
            Tile { heights, range }
        })
    }

    /// The lowest and the highest height of the whole land. It makes every tile.
    pub fn range(&self) -> [Number; 2] {
        let join = |[low, high]: [Number; 2], [other, higher]: [Number; 2]| {
            [low.min(other), high.max(higher)]
        };
        match &self.heights {
            Heights::Grid(grid) => grid
                .iter()
                .fold([grid[0]; 2], |all, &one| join(all, [one; 2])),
            Heights::Rule(_) => {
                self.make_tiles();
                self.places().fold(self.tile(0, 0).range, |all, [x, z]| {
                    join(all, self.tile(x, z).range)
                })
            }
        }
    }

    /// Where the tiles of a land from a function lie.
    fn places(&self) -> impl Iterator<Item = [i32; 2]> + use<> {
        let [wide, deep] = self.cells.map(|side| (side - 1).div_euclid(TILE_CELLS) + 1);
        (0..deep).flat_map(move |z| (0..wide).map(move |x| [x, z]))
    }

    /// Make every tile there is not yet, on a few threads.
    pub(crate) fn make_tiles(&self) {
        let wide = self.cells[0].div_euclid(TILE_CELLS) + 1;
        let made = |&[x, z]: &[i32; 2]| self.tiles[index(z) * index(wide) + index(x)].get();
        let missing: Vec<_> = self.places().filter(|at| made(at).is_none()).collect();
        if !missing.is_empty() {
            let _made = spread(missing.len(), |at| {
                let [x, z] = missing[at];
                self.tile(x, z).range
            });
        }
    }

    /// Whether another land from a function has the same height at every point. Two that differ are
    /// often told apart by a few of them, and then no more are asked for.
    pub fn same_heights(&self, other: &Self) -> bool {
        let stands = |land: &Self| (land.cells, land.cell, land.origin);
        if stands(self) != stands(other) {
            return false;
        }
        let step = self.cells.map(|side| (side / 16).max(1));
        let few = (0..=16).flat_map(|z| (0..=16).map(move |x| [x * step[0], z * step[1]]));
        for [x, z] in few {
            if self.height(x, z).to_bits() != other.height(x, z).to_bits() {
                return false;
            }
        }
        self.make_tiles();
        other.make_tiles();
        self.places().all(|[x, z]| {
            let pair = self
                .tile(x, z)
                .heights
                .iter()
                .zip(&other.tile(x, z).heights);
            pair.into_iter().all(|(a, b)| a.to_bits() == b.to_bits())
        })
    }

    /// The height at a corner of the grid. Past an edge, the edge goes on. A tile that is not made
    /// yet stays so, and one point of it is asked.
    pub fn height(&self, x: i32, z: i32) -> Number {
        let (x, z) = (x.clamp(0, self.cells[0]), z.clamp(0, self.cells[1]));
        match &self.heights {
            Heights::Grid(grid) => grid[index(z) * index(self.cells[0] + 1) + index(x)],
            Heights::Rule(rule) => {
                let wide = self.cells[0].div_euclid(TILE_CELLS) + 1;
                let slot = index(z / TILE_CELLS) * index(wide) + index(x / TILE_CELLS);
                match self.tiles[slot].get() {
                    Some(tile) => {
                        let at = index(z % TILE_CELLS) * index(TILE_SIDE) + index(x % TILE_CELLS);
                        tile.heights[at]
                    }
                    None => self.ask(rule, x, z),
                }
            }
        }
    }

    /// How steeply the ground rises at a corner of the grid, along x and along z, over the cells on
    /// either side of it.
    pub fn slope(&self, x: i32, z: i32) -> [Number; 2] {
        let across = self.cell * n(2);
        [
            (self.height(x + 1, z) - self.height(x - 1, z)) / across,
            (self.height(x, z + 1) - self.height(x, z - 1)) / across,
        ]
    }

    /// The two soils at a corner of the grid.
    #[must_use]
    pub fn mix(&self, x: i32, z: i32) -> Mix {
        self.mix_at([n(x), n(z)], self.height(x, z), self.slope(x, z))
    }

    /// The two soils at a point `at` cells along x and z, of this height and slope.
    pub(crate) fn mix_at(&self, at: [Number; 2], height: Number, [dx, dz]: [Number; 2]) -> Mix {
        let along = |axis: usize| self.origin[axis] + self.cell * at[axis];
        Mix::of(
            &self.soils,
            &Spot {
                x: along(0),
                z: along(1),
                height,
                slope: (dx * dx + dz * dz).sqrt(),
                across: [at[0] / n(self.cells[0]), at[1] / n(self.cells[1])],
            },
        )
    }

    /// The three corners of the triangle a point of the world is in, and how much of the point each
    /// is, or none off the land.
    fn triangle(&self, x: Number, z: Number) -> Option<[([i32; 2], Number); 3]> {
        let along = |at: Number, axis: usize| {
            let cells = (at - self.origin[axis]) / self.cell;
            // A comparison with a point that is not a number is false.
            (cells >= Number::ZERO && cells <= n(self.cells[axis])).then(|| {
                let first = cells.floor().to_i32().min(self.cells[axis] - 1);
                (first, cells - n(first))
            })
        };
        let ((x, u), (z, v)) = (along(x, 0)?, along(z, 1)?);
        let one = Number::ONE;
        // The cell is cut from its lowest x and z to its highest.
        let (middle, weights) = if u > v {
            ([x + 1, z], [one - u, u - v, v])
        } else {
            ([x, z + 1], [one - v, v - u, u])
        };
        let [first, between, last] = weights;
        Some([([x, z], first), (middle, between), ([x + 1, z + 1], last)])
    }

    /// The height of the ground at a point of the world, or none off the land.
    pub fn surface(&self, x: Number, z: Number) -> Option<Number> {
        let corners = self.triangle(x, z)?;
        Some(
            corners
                .iter()
                .fold(Number::ZERO, |height, &([x, z], weight)| {
                    height + self.height(x, z) * weight
                }),
        )
    }

    /// The soil there is most of at a point of the world, by its number, or none off the land.
    ///
    /// It is found as the picture finds it, from the three corners of the triangle the point is in.
    #[must_use]
    pub fn soil_at(&self, x: Number, z: Number) -> Option<usize> {
        let mut lies = [(0_u8, Number::ZERO); 6];
        let mut add = |soil: u8, weight: Number| {
            let place = lies
                .iter()
                .position(|&(known, held)| known == soil && held > Number::ZERO);
            let place = place.or_else(|| lies.iter().position(|&(_, held)| held <= Number::ZERO));
            if let Some(place) = place {
                lies[place] = (soil, lies[place].1 + weight);
            }
        };
        for ([x, z], weight) in self.triangle(x, z)? {
            let mix = self.mix(x, z);
            let less = n(i32::from(mix.share)) / n(255);
            add(mix.most, weight * (Number::ONE - less));
            add(mix.less, weight * less);
        }
        let mut most = lies[0];
        for &next in &lies[1..] {
            if next.1 > most.1 {
                most = next;
            }
        }
        Some(usize::from(most.0))
    }
}

impl fmt::Debug for Land {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [wide, deep] = self.cells;
        let made = self
            .tiles
            .iter()
            .filter(|tile| tile.get().is_some())
            .count();
        write!(
            f,
            "Land({wide} by {deep} cells of {:?} m, {made} tiles made)",
            self.cell
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI32, Ordering};

    use super::*;
    use crate::Noise;

    fn shaped(cells: i32, rule: impl Fn(Number, Number) -> Number + Send + Sync + 'static) -> Land {
        let half = n(-cells / 2);
        let rock = Soil {
            steep: Some([Number::literal(0.4), Number::literal(0.6)]),
            ..Soil::default()
        };
        Land::new(
            [cells; 2],
            Number::ONE,
            [half; 2],
            Heights::Rule(Box::new(rule)),
            vec![Soil::default(), rock],
        )
        .unwrap()
    }

    #[test]
    fn two_lands_are_told_apart_by_a_few_heights_or_by_one() {
        let asked = Arc::new(AtomicI32::new(0));
        let slope = |bump: i32, asked: &Arc<AtomicI32>| {
            let asked = Arc::clone(asked);
            shaped(256, move |x, z| {
                asked.fetch_add(1, Ordering::Relaxed);
                // One height of all of them, on none of the few.
                let here = x == n(-3) && z == n(5);
                x * Number::literal(0.5) + if here { n(bump) } else { Number::ZERO }
            })
        };
        assert!(slope(0, &asked).same_heights(&slope(0, &asked)));
        assert!(!slope(0, &asked).same_heights(&slope(1, &asked)));
        asked.store(0, Ordering::Relaxed);
        let level = shaped(256, |_, _| n(400));
        assert!(!slope(0, &asked).same_heights(&level));
        assert_eq!(asked.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_tile_and_a_single_point_give_one_height() {
        const LAND: Noise = Noise::new(7);
        let rule = |x: Number, z: Number| LAND.hills(x, z, n(90)) * n(30);
        let (land, fresh) = (shaped(256, rule), shaped(256, rule));
        assert_eq!(
            land.tiles
                .iter()
                .filter(|tile| tile.get().is_some())
                .count(),
            0
        );
        let tile = land.tile(1, 2);
        for (at, [x, z]) in [
            (0, [64, 128]),
            (65 * 3 + 9, [73, 131]),
            (65 * 65 - 1, [128, 192]),
        ] {
            assert_eq!(tile.heights()[at], fresh.height(x, z));
            assert_eq!(land.height(x, z), fresh.height(x, z));
        }
        let [low, high] = tile.range();
        assert!(low < high && tile.heights().iter().all(|&h| h >= low && h <= high));
        // Past the edge, the edge goes on, in a tile too.
        assert_eq!(land.height(900, 3), land.height(256, 3));
        assert_eq!(land.tile(4, 0).heights()[3], land.height(256, 0));
        assert!(land.fault().is_none());
    }

    #[test]
    fn a_function_that_is_no_function_is_found_out() {
        let wrong = shaped(128, |x, _| if x == n(3) { x / Number::ZERO } else { x });
        assert_eq!(wrong.height(67, 1), Number::ZERO);
        let Some(Fault::Height { at, .. }) = wrong.fault() else {
            panic!("{:?}", wrong.fault());
        };
        assert_eq!(at, [n(3), n(-63)]);

        let asked = AtomicI32::new(0);
        let fickle = shaped(256, move |x, _| {
            x + n(asked.fetch_add(1, Ordering::Relaxed) / 5_000)
        });
        for tile in 0..16 {
            fickle.tile(tile % 4, tile / 4);
        }
        assert!(matches!(fickle.fault(), Some(Fault::TwoAnswers { .. })));
    }

    #[test]
    fn the_soil_at_a_point_is_the_one_there_is_most_of() {
        // Level ground that breaks into a slope of 45 degrees at x = 0.
        let land = shaped(128, |x, _| x.max(Number::ZERO));
        let at = |x: f32| land.soil_at(Number::literal(x), n(5));
        assert_eq!(
            [at(-20.0), at(-2.4), at(1.6), at(30.0)],
            [Some(0), Some(0), Some(1), Some(1)]
        );
        let height = |x: f32| land.surface(Number::literal(x), n(5));
        assert_eq!(
            [height(-3.0), height(2.5), height(64.5)],
            [Some(n(0)), Some(n(5) / n(2)), None]
        );
        assert_eq!([at(-64.5), at(64.5), at(f32::NAN)], [None; 3]);
    }

    #[test]
    fn a_grid_needs_a_height_for_every_corner() {
        let land = |cells, heights: usize| {
            let grid = Heights::Grid(vec![n(1); heights].into());
            Land::new([cells, 2], n(2), [n(0); 2], grid, vec![Soil::default()])
        };
        assert!(land(3, 11).is_none() && land(0, 3).is_none());
        let land = land(3, 12).unwrap();
        assert_eq!(
            (land.height(3, 2), land.place([3, 2])),
            (n(1), [n(6), n(4)])
        );
    }
}
