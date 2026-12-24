//! Which pages the device holds, what each still waits for, and what a picture draws of them.
use std::{collections::HashMap, sync::Arc};

use thrum_land::{Land, Page, PageKey, Paint};
use thrum_render::contribution::ShadowBounds;

use crate::{
    maker::Want,
    select::{Cone, Eye, PATCH, Patch, RING, Selection, select},
};

/// Texels a cell in a page that is painted whole.
pub(crate) const SHARP: i32 = 4;
/// Seconds in which ground that arrives comes up, and in which a page sharpens.
const ARRIVES: f32 = 0.3;
/// Layers a device surely has in one array.
const LAYERS: usize = 256;
/// Painted pages to hold. Each has two layers.
const PAINTED: usize = 120;

/// One page on the device.
struct Held {
    heights: u32,
    /// The layer of its soils near by, or of its picture far off.
    picture: u32,
    /// Texels a cell its picture has, or zero before the first.
    density: i32,
    /// What its next picture is painted from, and how many texels a cell that has.
    source: Option<(i32, Paint)>,
    /// The next picture is painted in this frame, which may still be thrown away.
    painting: bool,
    /// How far it has come up, and sharpened, from 0 to 1.
    arrived: f32,
    sharpened: f32,
    used: u64,
    /// The lowest and highest ground in each quarter.
    ranges: [[f32; 2]; 4],
}

impl Held {
    fn drawable(&self) -> bool {
        self.density > 0 || self.painting
    }

    /// Texels a pixel has to cover at least, so that it finds only what is painted.
    fn blur(&self) -> f32 {
        let coarse = 4.2;
        coarse + (1.0 - coarse) * self.sharpened
    }
}

/// Free layers of the device's three arrays.
struct Layers {
    heights: Vec<u32>,
    near: Vec<u32>,
    painted: Vec<u32>,
}

/// A page's numbers to send to the device.
pub(crate) struct Send {
    pub(crate) heights: u32,
    pub(crate) near: Option<u32>,
    pub(crate) page: Page,
}

/// A page to paint in this frame.
pub(crate) struct Painting {
    pub(crate) key: PageKey,
    pub(crate) density: i32,
    pub(crate) layer: u32,
}

/// One patch as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Square {
    corners: [i32; 4],
    shape: [u32; 4],
    picture: [u32; 4],
}

/// What one picture draws.
#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) selection: Selection,
    pub(crate) squares: Vec<(Square, ShadowBounds)>,
    /// The walls down from the land's edge. They close it, so a low Sun does not shine in under it.
    pub(crate) walls: Vec<(Square, ShadowBounds)>,
}

pub(crate) struct Pages {
    pub(crate) land: Arc<Land>,
    top: u8,
    held: HashMap<PageKey, Held>,
    free: Layers,
    frame: u64,
    /// The pages this picture lacks, or has too coarse, the most wanted first.
    pub(crate) wants: Vec<Want>,
    /// Every nth page is never made, for tests of late ground.
    lose: Option<u32>,
}

/// Layers for a land: of heights, of near soils and of painted pages.
pub(crate) fn sizes(land: &Land) -> [usize; 3] {
    let [wide, deep] = land.cells();
    let pages = |level: u8| {
        let side = PageKey { level, x: 0, z: 0 }.side();
        let along = |cells: i32| usize::try_from((cells + side - 1) / side).unwrap_or(1);
        along(wide) * along(deep)
    };
    let far: usize = (1..=land.top()).map(pages).sum();
    [
        (pages(0) + far).min(LAYERS),
        pages(0).min(LAYERS),
        far.min(PAINTED),
    ]
}

fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn whole(value: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
    let value = value as f32;
    value
}

impl Pages {
    pub(crate) fn new(land: Arc<Land>) -> Self {
        let free = |count: usize| (0..number(count)).rev().collect();
        let [heights, near, painted] = sizes(&land).map(free);
        Self {
            top: land.top(),
            land,
            held: HashMap::new(),
            free: Layers {
                heights,
                near,
                painted,
            },
            frame: 1,
            wants: Vec::new(),
            lose: None,
        }
    }

    pub(crate) fn lose(&mut self, every: Option<u32>) {
        self.lose = every;
    }

    fn lost(&self, key: PageKey) -> bool {
        // A page as coarse as eight metres a height is never late.
        self.lose.is_some_and(|every| {
            let seed = key.x.cast_unsigned().wrapping_mul(198_491_317)
                ^ key.z.cast_unsigned().wrapping_mul(6_542_989)
                ^ u32::from(key.level).wrapping_mul(0x9E37_79B1);
            let mixed = (seed ^ (seed >> 16)).wrapping_mul(0x045D_9F3B);
            key.level < 3 && (mixed ^ (mixed >> 15)).is_multiple_of(every)
        })
    }

    /// Whether nothing of this land has been drawn yet.
    pub(crate) fn fresh(&self) -> bool {
        self.held.is_empty()
    }

    /// Give a made page its layers. What has to be sent comes back, or nothing where there is no
    /// room or the page is held as sharp already.
    pub(crate) fn accept(&mut self, want: Want, mut page: Page) -> Option<Send> {
        let key = want.key;
        let paint = page.paint.take();
        if let Some(held) = self.held.get_mut(&key) {
            if let Some(paint) = paint
                && want.density
                    > held
                        .density
                        .max(held.source.as_ref().map_or(0, |(d, _)| *d))
            {
                held.source = Some((want.density, paint));
                held.painting = false;
            }
            return None;
        }
        let near = key.level == 0;
        if self.free.heights.is_empty() {
            self.evict(|_| true)?;
        }
        if if near {
            &self.free.near
        } else {
            &self.free.painted
        }
        .is_empty()
        {
            self.evict(|other| (other.level == 0) == near)?;
        }
        let heights = self.free.heights.pop()?;
        let picture = if near {
            self.free.near.pop()?
        } else {
            self.free.painted.pop()?
        };
        self.held.insert(
            key,
            Held {
                heights,
                picture,
                density: if near { SHARP } else { 0 },
                source: paint.map(|paint| (want.density, paint)),
                painting: false,
                arrived: 0.0,
                sharpened: if near || want.density == SHARP {
                    1.0
                } else {
                    0.0
                },
                used: self.frame,
                ranges: quarters(&page.heights),
            },
        );
        Some(Send {
            heights,
            near: near.then_some(picture),
            page,
        })
    }

    /// Whether each of these is held as sharp as it was asked for.
    pub(crate) fn holds(&self, wants: &[Want]) -> bool {
        wants.iter().all(|want| {
            self.held.get(&want.key).is_some_and(|held| {
                let source = held.source.as_ref().map_or(0, |(density, _)| *density);
                held.density.max(source) >= want.density
            })
        })
    }

    /// Give up the page that was wanted longest ago, unless it was wanted in the last picture.
    fn evict(&mut self, kind: impl Fn(&PageKey) -> bool) -> Option<()> {
        let old = self
            .held
            .iter()
            .filter(|(key, held)| kind(key) && held.used + 2 < self.frame)
            .min_by_key(|(key, held)| (held.used, **key))
            .map(|(key, _)| *key)?;
        let held = self.held.remove(&old)?;
        self.free.heights.push(held.heights);
        if old.level == 0 {
            self.free.near.push(held.picture);
        } else {
            self.free.painted.push(held.picture);
        }
        Some(())
    }

    /// Choose what to paint in this frame, within so many texels, the coarse first.
    pub(crate) fn paint(&mut self, mut texels: usize) -> Vec<Painting> {
        let mut next: Vec<_> = self
            .held
            .iter_mut()
            .filter_map(|(key, held)| {
                held.painting = false;
                let (density, paint) = held.source.as_ref()?;
                Some((
                    *density,
                    std::cmp::Reverse(key.level),
                    key.x,
                    key.z,
                    paint.texels.len(),
                ))
            })
            .collect();
        next.sort_unstable();
        let mut out = Vec::new();
        for (density, std::cmp::Reverse(level), x, z, count) in next {
            // One page is always painted, so a small budget is slow and never stuck.
            if !out.is_empty() && count > texels {
                break;
            }
            texels = texels.saturating_sub(count);
            let key = PageKey { level, x, z };
            if let Some(held) = self.held.get_mut(&key) {
                held.painting = true;
                out.push(Painting {
                    key,
                    density,
                    layer: held.picture,
                });
            }
        }
        out
    }

    pub(crate) fn source(&self, key: PageKey) -> Option<&Paint> {
        Some(&self.held.get(&key)?.source.as_ref()?.1)
    }

    /// The frame that painted was sent to the device.
    pub(crate) fn submitted(&mut self) {
        for held in self.held.values_mut() {
            if std::mem::take(&mut held.painting)
                && let Some((density, _)) = held.source.take()
            {
                held.density = density;
            }
        }
    }

    /// Whether a page can be drawn: it is there, and so is the coarser one it turns into.
    fn ready(&self, key: PageKey) -> bool {
        self.held.get(&key).is_some_and(Held::drawable)
            && (key.level >= self.top || self.held.get(&key.above()).is_some_and(Held::drawable))
    }

    /// Choose the squares of a picture. `seconds` have passed since the last one, or all is to
    /// stand as it will in the end where none is given.
    pub(crate) fn draw(&mut self, eye: Eye, seconds: Option<f32>, out: &mut Drawn) {
        self.frame += 1;
        out.squares.clear();
        out.walls.clear();
        self.want(eye, &mut out.selection);
        let root = PageKey {
            level: self.top,
            x: 0,
            z: 0,
        };
        if !self.ready(root) {
            out.selection = Selection::default();
            return;
        }
        let mut late = Vec::new();
        let mut arriving = Vec::new();
        for (key, held) in &mut self.held {
            if !held.drawable() {
                continue;
            }
            let share = seconds.map_or(1.0, |seconds| seconds / ARRIVES);
            let painted = held.source.as_ref().filter(|_| held.painting);
            if held.density.max(painted.map_or(0, |(density, _)| *density)) == SHARP {
                held.sharpened = (held.sharpened + share).min(1.0);
            }
            if key.level < self.top && held.arrived < 1.0 {
                arriving.push(*key);
            }
            held.arrived = (held.arrived + share).min(1.0);
        }
        // One that comes up under one that is late waits for it.
        arriving.sort_unstable();
        for key in arriving {
            if self.ready(key)
                && let Some(held) = self.held.get(&key)
                && held.arrived < 1.0
            {
                late.push((key, Cone::over(key, held.arrived)));
            }
        }
        loop {
            let cones: Vec<_> = late.iter().map(|(_, cone)| *cone).collect();
            select(self.land.cells(), self.top, eye, &cones, &mut out.selection);
            let before = late.len();
            let mut wholly = |key: PageKey| {
                if key.level < self.top
                    && !late.iter().any(|(known, cone)| {
                        *known == key && cone.reach >= RING * whole(key.stride())
                    })
                {
                    late.push((key, Cone::over(key, 0.0)));
                }
            };
            for patch in &out.selection.patches {
                let key = patch.page();
                if !self.ready(key) {
                    wholly(key);
                }
            }
            if late.len() == before
                && let Some(key) = out.selection.crowded
            {
                let mut key = key;
                // Its own page counts as late, or the one over it where it does so already.
                while key.level < self.top && late.len() == before {
                    if !late.iter().any(|(known, _)| *known == key) {
                        late.push((key, Cone::over(key, 0.0)));
                    }
                    key = key.above();
                }
            }
            if late.len() == before {
                break;
            }
        }
        let floor = self.floor();
        for patch in &out.selection.patches {
            let Some((square, bounds)) = self.square(patch) else {
                continue;
            };
            out.squares.push((square, bounds));
            for side in self.ends(patch) {
                let mut wall = square;
                wall.picture[3] = side;
                let foot = [0, 1].map(|axis| self.at(axis, patch.corner[axis]));
                let foot = [foot[0], floor, foot[1]];
                let down = ShadowBounds::new(foot, foot).map_or(bounds, |foot| foot.union(bounds));
                out.walls.push((wall, down));
            }
        }
    }

    /// The sides of a patch that lie on the edge of the land: north, south, west and east.
    fn ends(&self, patch: &Patch) -> impl Iterator<Item = u32> + use<> {
        let side = PATCH << patch.level;
        let [x, z] = [0, 1].map(|axis| {
            let first = patch.corner[axis];
            [first == 0, first + side >= self.land.cells()[axis]]
        });
        let ends = [z[0], z[1], x[0], x[1]];
        (0..)
            .zip(ends)
            .filter_map(|(side, end)| end.then_some(side))
    }

    /// Where a line of cells lies in the world, along x or along z.
    fn at(&self, axis: usize, cells: i32) -> f32 {
        let cells = cells.min(self.land.cells()[axis]);
        float(self.land.origin()[axis]) + whole(cells) * float(self.land.cell())
    }

    /// Note the pages that the eye should have, and will have a little farther on.
    fn want(&mut self, eye: Eye, scratch: &mut Selection) {
        let ahead = Eye {
            lens: eye.lens * 0.8,
            ..eye
        };
        select(self.land.cells(), self.top, ahead, &[], scratch);
        let mut keys: Vec<PageKey> = scratch.patches.iter().map(Patch::page).collect();
        for level in 0..self.top {
            // Each turns into the coarser one over it.
            let over: Vec<_> = keys
                .iter()
                .filter(|key| key.level == level)
                .map(|key| key.above())
                .collect();
            keys.extend(over);
        }
        keys.sort_unstable();
        keys.dedup();
        let away = |key: PageKey| {
            let half = whole(key.side()) / 2.0;
            let [x, z] = key.corner().map(|at| whole(at) + half);
            (x - eye.at[0]).hypot(z - eye.at[1]) / whole(key.stride())
        };
        let mut wants = Vec::new();
        for key in keys {
            let held = self.held.get_mut(&key).map(|held| {
                held.used = self.frame;
                held.density
                    .max(held.source.as_ref().map_or(0, |(density, _)| *density))
            });
            let density = match held {
                None if self.lost(key) => continue,
                None => 1,
                Some(density) if density < SHARP => SHARP,
                Some(_) => continue,
            };
            // First whatever has nothing, the coarse before the fine, then what is near.
            let order = if density == 1 {
                -f32::from(key.level)
            } else {
                away(key)
            };
            wants.push((density, order, Want { key, density }));
        }
        wants.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        self.wants = wants.into_iter().map(|(.., want)| want).collect();
    }

    fn square(&self, patch: &Patch) -> Option<(Square, ShadowBounds)> {
        let key = patch.page();
        let held = self.held.get(&key)?;
        let over = self.held.get(&key.above()).filter(|_| key.level < self.top);
        let corner = key.corner();
        let quarter =
            usize::from(patch.corner[0] > corner[0]) + 2 * usize::from(patch.corner[1] > corner[1]);
        let [low, high] = held.ranges[quarter];
        // A slid vertex stands on one that is a cell of the patch before it.
        let side = PATCH << patch.level;
        let bounds = ShadowBounds::new(
            [
                self.at(0, patch.corner[0]),
                low,
                self.at(1, patch.corner[1]),
            ],
            [
                self.at(0, patch.corner[0] + side),
                high,
                self.at(1, patch.corner[1] + side),
            ],
        )?;
        let pack = |blur: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a blur is from 1 to 4.2"
            )]
            let value = (blur * 32.0) as u32;
            value.min(255)
        };
        let blur = pack(held.blur()) | over.map_or(0, |over| pack(over.blur())) << 8;
        Some((
            Square {
                corners: [patch.corner[0], patch.corner[1], corner[0], corner[1]],
                shape: [
                    u32::from(patch.level),
                    held.heights,
                    patch.cones[0],
                    patch.cones[1],
                ],
                picture: [held.picture, over.map_or(0, |over| over.picture), blur, 0],
            },
            bounds,
        ))
    }

    /// A height under all the ground that is held.
    pub(crate) fn floor(&self) -> f32 {
        self.range().map_or(0.0, |[low, _]| low - 1.0)
    }

    fn range(&self) -> Option<[f32; 2]> {
        let ranges = self.held.values().flat_map(|held| held.ranges);
        ranges.reduce(|[low, high], [other, higher]| [low.min(other), high.max(higher)])
    }

    /// The box round all the ground that is held.
    pub(crate) fn bounds(&self) -> Option<ShadowBounds> {
        let [_, high] = self.range()?;
        let [wide, deep] = self.land.cells();
        ShadowBounds::new(
            [self.at(0, 0), self.floor(), self.at(1, 0)],
            [self.at(0, wide), high, self.at(1, deep)],
        )
    }
}

pub(crate) fn float(value: thrum_land::Number) -> f32 {
    f32::from_bits(value.to_bits())
}

/// The lowest and highest height in each quarter of a page, its edges and one row beyond included.
fn quarters(heights: &[f32]) -> [[f32; 2]; 4] {
    let side = usize::try_from(Page::SIDE).unwrap_or(0);
    let half = side / 2;
    let mut ranges = [[f32::INFINITY, f32::NEG_INFINITY]; 4];
    for (at, &height) in heights.iter().enumerate() {
        let (x, z) = (at % side, at / side);
        for (quarter, range) in ranges.iter_mut().enumerate() {
            let within = |at: usize, high: bool| if high { at + 1 >= half } else { at <= half };
            if within(x, quarter & 1 != 0) && within(z, quarter & 2 != 0) {
                *range = [range[0].min(height), range[1].max(height)];
            }
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_land::{Heights, Number, Soil};

    #[test]
    fn a_wall_closes_every_edge_of_the_land_and_no_other_place() {
        let n = Number::literal;
        let rises = Box::new(move |x: Number, _: Number| x * n(0.25));
        let soils = vec![Soil::default()];
        let land = Land::new([512, 320], n(2.0), [n(0.0); 2], Heights::Rule(rises), soils);
        let mut pages = Pages::new(Arc::new(land.expect("land")));
        let mut drawn = Drawn::default();
        let eye = Eye {
            at: [130.0, 40.0],
            lens: 1.0,
        };
        loop {
            pages.draw(eye, None, &mut drawn);
            if pages.wants.is_empty() {
                break;
            }
            for (want, page) in crate::maker::make_all(&pages.land, &pages.wants) {
                pages.accept(want, page);
            }
            pages.paint(usize::MAX);
        }
        let mut lengths = [0; 4];
        for (wall, _) in &drawn.walls {
            let [x, z, ..] = wall.corners;
            let side = PATCH << wall.shape[0];
            let ends = [z == 0, z + side >= 320, x == 0, x + side >= 512];
            let on = wall.picture[3] as usize;
            assert!(ends[on], "{x} {z} on side {on}");
            // The last patches reach over the edge, and end on it.
            let within = if on < 2 { 512 - x } else { 320 - z };
            lengths[on] += side.min(within);
        }
        assert_eq!(lengths, [512, 512, 320, 320]);
        assert!(
            (pages.floor() + 1.0).abs() < 1e-6,
            "a metre under the lowest"
        );
    }
}
