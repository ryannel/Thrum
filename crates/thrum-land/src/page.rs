//! What a square of the picture is made from.

use std::ops::Range;

use thrum_core::profile::Number;

use crate::{Land, TILE_CELLS, index, n};

/// A square of ground of 64 by 64 cells at a stride of 1, 2, 4, … cells: `level` doublings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageKey {
    /// The stride is two to this power.
    pub level: u8,
    /// Pages of this level before it along x.
    pub x: i32,
    /// Pages of this level before it along z.
    pub z: i32,
}

impl PageKey {
    /// Cells of the land between two heights of the page.
    #[must_use]
    pub const fn stride(self) -> i32 {
        1 << self.level
    }

    /// Cells of the land along a side.
    #[must_use]
    pub const fn side(self) -> i32 {
        TILE_CELLS << self.level
    }

    /// Its first corner, in cells of the land.
    #[must_use]
    pub const fn corner(self) -> [i32; 2] {
        [self.x * self.side(), self.z * self.side()]
    }

    /// The page of twice the stride that holds it.
    #[must_use]
    pub const fn above(self) -> Self {
        Self {
            level: self.level + 1,
            x: self.x.div_euclid(2),
            z: self.z.div_euclid(2),
        }
    }
}

/// A page's heights and soils.
pub struct Page {
    /// Which square it is.
    pub key: PageKey,
    /// Heights at the page's stride, row by row, [`Self::SIDE`] a side: [`Self::EDGE`] before its
    /// first corner and as many after its last.
    pub heights: Vec<f32>,
    /// The lowest and the highest of them.
    pub range: [f32; 2],
    /// The soils at each corner of its cells, packed ([`Mix::packed`](crate::Mix::packed)), row by
    /// row. A page of the finest level alone has them.
    pub soils: Vec<u32>,
    /// What its far picture is painted from. The finest level has none.
    pub paint: Option<Paint>,
}

/// One texel of a page to paint: its soils packed, the ground's normal and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Texel {
    /// The soils ([`Mix::packed`](crate::Mix::packed)).
    pub soils: u32,
    /// The unit normal's x in the low and z in the high 16 bits, as signed fractions of 32,767.
    pub normal: u32,
    /// The ground's height in metres, by which a cliff's soil is laid on its side.
    pub height: f32,
}

/// What a page's picture is painted from.
pub struct Paint {
    /// Texels along a side, with [`Self::EDGE`] a cell more at either end.
    pub side: i32,
    /// The texels, row by row.
    pub texels: Vec<Texel>,
}

impl Paint {
    /// Cells of a page that its picture goes on for past either edge, so that a filter finds the
    /// neighbour's ground there.
    pub const EDGE: i32 = 2;

    /// Texels along a side at so many a cell.
    #[must_use]
    pub const fn side(density: i32) -> i32 {
        (TILE_CELLS + 2 * Self::EDGE) * density
    }
}

fn float(value: Number) -> f32 {
    f32::from_bits(value.to_bits())
}

fn normal([dx, dz]: [Number; 2]) -> u32 {
    let long = (dx * dx + dz * dz + Number::ONE).sqrt();
    let part = |rise: Number| {
        let whole = (-rise / long * n(32_767)).round().to_i32();
        whole.cast_unsigned() & 0xffff
    };
    part(dx) | part(dz) << 16
}

impl Page {
    /// Heights the page has beyond either edge.
    pub const EDGE: i32 = 2;
    /// Heights along a side of [`Self::heights`].
    pub const SIDE: i32 = TILE_CELLS + 1 + 2 * Self::EDGE;
}

/// A page being made, a little at a time.
pub struct PageWork {
    key: PageKey,
    density: i32,
    /// Tiles to make before anything is read from them.
    tiles: Vec<[i32; 2]>,
    heights: Vec<f32>,
    soils: Vec<u32>,
    texels: Vec<Texel>,
}

/// Rows of texels painted at a time.
const ROWS: i32 = 16;

impl PageWork {
    /// Begin the page of a square, with `density` texels a cell to paint: 1, 2 or 4.
    #[must_use]
    pub fn new(land: &Land, key: PageKey, density: i32) -> Self {
        let mut tiles = Vec::new();
        // Where nearly every cell is read, tiles are quicker than so many single questions.
        if land.by_tiles() && (key.level == 0 || (density > 1 && key.stride() <= density)) {
            let reach = if key.level == 0 { 0 } else { 2 * key.stride() };
            let [across, down] = [0, 1].map(|axis| {
                let last = land.cells()[axis] - 1;
                let first = (key.corner()[axis] - reach).clamp(0, last);
                let end = (key.corner()[axis] + key.side() - 1 + reach).clamp(0, last);
                first / TILE_CELLS..=end / TILE_CELLS
            });
            tiles.extend(down.flat_map(|z| across.clone().map(move |x| [x, z])));
        }
        Self {
            key,
            density,
            tiles,
            heights: Vec::new(),
            soils: Vec::new(),
            texels: Vec::new(),
        }
    }

    /// Do a part of the work that takes under a millisecond. It is true once all is done.
    pub fn step(&mut self, land: &Land) -> bool {
        if let Some([x, z]) = self.tiles.pop() {
            land.tile(x, z);
            return false;
        }
        if self.heights.is_empty() {
            self.heights = land.page_heights(self.key);
            return false;
        }
        if self.key.level == 0 {
            if self.soils.is_empty() {
                self.soils = land.page_soils(self.key);
            }
            return true;
        }
        let side = Paint::side(self.density);
        let first = i32::try_from(self.texels.len()).unwrap_or(i32::MAX) / side;
        let rows = first..(first + ROWS).min(side);
        let done = rows.end == side;
        if self.key.stride() >= self.density {
            land.coarse(self.key, self.density, rows, &mut self.texels);
        } else {
            land.fine(self.key, self.density, rows, &mut self.texels);
        }
        done
    }

    /// The page, with whatever of it was still to be done.
    #[must_use]
    pub fn finish(mut self, land: &Land) -> Page {
        while !self.step(land) {}
        let range = self.heights.iter().fold(
            [f32::INFINITY, f32::NEG_INFINITY],
            |[low, high], &height| [low.min(height), high.max(height)],
        );
        Page {
            key: self.key,
            heights: self.heights,
            range,
            soils: self.soils,
            paint: (!self.texels.is_empty()).then(|| Paint {
                side: Paint::side(self.density),
                texels: self.texels,
            }),
        }
    }
}

impl Land {
    /// The highest level a page of this land has: one page holds it all.
    #[must_use]
    pub fn top(&self) -> u8 {
        let [wide, deep] = self.cells();
        let tiles = (wide.max(deep) + TILE_CELLS - 1) / TILE_CELLS;
        u8::try_from(tiles.cast_unsigned().next_power_of_two().ilog2()).unwrap_or(0)
    }

    /// Whether a page holds any of the land.
    #[must_use]
    pub fn holds(&self, key: PageKey) -> bool {
        let ([x, z], [wide, deep]) = (key.corner(), self.cells());
        key.level <= self.top() && (0..wide).contains(&x) && (0..deep).contains(&z)
    }

    /// The heights and soils of a square, with `density` texels a cell to paint: 1, 2 or 4. More
    /// than one thread may ask at a time.
    #[must_use]
    pub fn page(&self, key: PageKey, density: i32) -> Page {
        PageWork::new(self, key, density).finish(self)
    }

    fn page_heights(&self, key: PageKey) -> Vec<f32> {
        let (stride, [west, north]) = (key.stride(), key.corner());
        let along = -Page::EDGE..=TILE_CELLS + Page::EDGE;
        along
            .clone()
            .flat_map(|row| along.clone().map(move |column| (column, row)))
            .map(|(column, row)| float(self.height(west + column * stride, north + row * stride)))
            .collect()
    }

    fn page_soils(&self, key: PageKey) -> Vec<u32> {
        let [west, north] = key.corner();
        let corners = (0..=TILE_CELLS).flat_map(|z| (0..=TILE_CELLS).map(move |x| [x, z]));
        corners
            .map(|[x, z]| self.mix(west + x, north + z).packed())
            .collect()
    }

    /// Rows of texels as wide as a cell of the land or wider. Each lies between four heights.
    fn coarse(&self, key: PageKey, density: i32, rows: Range<i32>, texels: &mut Vec<Texel>) {
        let (step, side) = (key.stride() / density, Paint::side(density));
        let [west, north] = key.corner().map(|at| at - Paint::EDGE * key.stride());
        let across = |row: i32| -> Vec<Number> {
            let height = |column: i32| self.height(west + column * step, north + row * step);
            (0..=side).map(height).collect()
        };
        let spacing = self.cell() * n(2 * step);
        let half = n(step) / n(2);
        let mut above = across(rows.start);
        for row in rows {
            let under = across(row + 1);
            for column in 0..side {
                let at = index(column);
                let [a, b, c, d] = [above[at], above[at + 1], under[at], under[at + 1]];
                let slope = [(b + d - a - c) / spacing, (c + d - a - b) / spacing];
                let middle = [n(west + column * step) + half, n(north + row * step) + half];
                let height = (a + b + c + d) / n(4);
                texels.push(Texel {
                    soils: self.mix_at(middle, height, slope).packed(),
                    normal: normal(slope),
                    height: float(height),
                });
            }
            above = under;
        }
    }

    /// Rows of texels narrower than a cell. Each lies on one of the cell's two triangles, and its
    /// slope runs evenly between those of the corners, as light does over the ground that is drawn.
    fn fine(&self, key: PageKey, density: i32, rows: Range<i32>, texels: &mut Vec<Texel>) {
        let (split, side) = (density / key.stride(), Paint::side(density));
        let [west, north] = key.corner().map(|at| at - Paint::EDGE * key.stride());
        let across = |z: i32| -> Vec<_> {
            let corner = |x: i32| {
                (
                    self.height(west + x, north + z),
                    self.slope(west + x, north + z),
                )
            };
            (0..=side / split).map(corner).collect()
        };
        let part = |at: i32| (n(at % split) + Number::literal(0.5)) / n(split);
        let mut held = (
            rows.start / split,
            across(rows.start / split),
            across(rows.start / split + 1),
        );
        for row in rows {
            let z = row / split;
            if z != held.0 {
                held = (z, held.2, across(z + 1));
            }
            let (_, above, under) = &held;
            for column in 0..side {
                let x = column / split;
                let (u, v) = (part(column), part(row));
                let at = index(x);
                let (a, d) = (above[at], under[at + 1]);
                // The diagonal runs from the lowest x and z to the highest.
                let (between, [first, middle, last]) = if u > v {
                    (above[at + 1], [Number::ONE - u, u - v, v])
                } else {
                    (under[at], [Number::ONE - v, v - u, u])
                };
                let mix = |a: Number, b: Number, c: Number| a * first + b * middle + c * last;
                let slope = [0, 1].map(|axis| mix(a.1[axis], between.1[axis], d.1[axis]));
                let middle = [n(west + x) + u, n(north + z) + v];
                let height = mix(a.0, between.0, d.0);
                texels.push(Texel {
                    soils: self.mix_at(middle, height, slope).packed(),
                    normal: normal(slope),
                    height: float(height),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Heights, Soil};

    fn land(cells: i32) -> Land {
        let half = n(-cells / 2);
        let rock = Soil {
            steep: Some([Number::literal(0.9), Number::literal(1.1)]),
            ..Soil::default()
        };
        // A slope of a half along x, with a step up at z = 0.
        let rule = |x: Number, z: Number| x / n(2) + if z > Number::ZERO { n(9) } else { n(0) };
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
    fn a_coarse_page_holds_the_heights_of_the_fine_ones_under_it() {
        let land = land(512);
        assert_eq!(land.top(), 3);
        let key = PageKey {
            level: 2,
            x: 1,
            z: 0,
        };
        let (coarse, fine) = (
            land.page(key, 1),
            land.page(
                PageKey {
                    level: 0,
                    x: 5,
                    z: 1,
                },
                4,
            ),
        );
        assert_eq!(
            PageKey {
                level: 0,
                x: 5,
                z: 1
            }
            .above()
            .above(),
            key
        );
        // The fine page begins at cells 320, 64: the coarse one's sixteenth height along both.
        let at = |page: &Page, x: i32, z: i32| page.heights[index((z + 2) * Page::SIDE + x + 2)];
        for (x, z) in [(0, 0), (4, 8), (64, 32)] {
            assert_eq!(at(&fine, x, z), at(&coarse, 16 + x / 4, 16 + z / 4));
        }
        assert!(coarse.soils.is_empty() && fine.paint.is_none());
        assert_eq!(fine.soils.len(), 65 * 65);
        assert_eq!(coarse.paint.unwrap().texels.len(), 68 * 68);
        assert!(
            land.holds(key)
                && !land.holds(PageKey {
                    level: 2,
                    x: 2,
                    z: 0
                })
        );
    }

    #[test]
    fn a_page_is_painted_from_the_slope_at_each_texel() {
        let land = land(256);
        for density in [1, 2, 4] {
            for level in [1, 2] {
                let page = land.page(PageKey { level, x: 0, z: 0 }, density);
                let paint = page.paint.unwrap();
                assert_eq!(paint.side, 68 * density);
                assert_eq!(paint.texels.len(), index(paint.side * paint.side));
                // A slope of a half leans the normal back along x.
                let open = paint.texels[index((paint.side + 1) * 10 * density)];
                let leans = (open.normal & 0xffff) as u16;
                let expected = -0.5 / 1.25_f32.sqrt() * 32_767.0;
                let off = f32::from(leans.cast_signed()) - expected;
                assert!(off.abs() < 1.0 && open.normal >> 16 == 0, "{open:?}");
                assert_eq!(open.soils, 0, "level enough for the first soil");
            }
        }
        // The step at z = 0 is rock, at the middle of a page two levels up.
        let page = land.page(
            PageKey {
                level: 2,
                x: 0,
                z: 0,
            },
            4,
        );
        let paint = page.paint.unwrap();
        let rows = |row: i32| paint.texels[index(row * paint.side + 40)].soils & 0xff;
        assert_eq!([rows(100), rows(136), rows(170)], [0, 1, 0]);
    }
}
