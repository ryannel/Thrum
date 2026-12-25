//! Which pages the device holds, what each still waits for, and what a picture draws of them.
use std::{collections::HashMap, sync::Arc};

use thrum_land::{Land, Page, PageKey, Paint};
use thrum_render::contribution::ShadowBounds;

use crate::{
    casts::Lying,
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
const PAINTED: usize = LAYERS / 2;
/// Of the lens a picture is seen through, what pages are asked for by: so they come before they show.
const AHEAD: f32 = 0.8;
/// Nearer than this no lens brings far ground.
const LONGEST: f32 = 0.25;

/// One page on the device.
struct Held {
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
    /// The most height a vertex of each quarter gains or loses as it slides.
    slides: [f32; 4],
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

/// Free layers of soils near by, and of painted pages.
struct Layers {
    near: Vec<u32>,
    painted: Vec<u32>,
}

/// A page's numbers to send to the device.
pub(crate) struct Send {
    /// Its place among the heights.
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

impl Square {
    /// Its first corner, in cells.
    pub(crate) const fn corner(&self) -> [i32; 2] {
        [self.corners[0], self.corners[1]]
    }

    pub(crate) const fn level(&self) -> u32 {
        self.shape[0]
    }
}

/// What one picture draws.
#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) selection: Selection,
    pub(crate) squares: Vec<(Square, ShadowBounds)>,
    /// The walls down from the land's edge. They close it, so a low Sun does not shine in under it.
    pub(crate) walls: Vec<(Square, ShadowBounds)>,
    /// The same patches as the maps of the Sun are told of them.
    pub(crate) lying: Vec<Lying>,
}

pub(crate) struct Pages {
    pub(crate) land: Arc<Land>,
    top: u8,
    held: HashMap<PageKey, Held>,
    free: Layers,
    /// How many near and how many painted pages there is room for.
    room: [usize; 2],
    /// How near a long lens may bring far ground, from [`LONGEST`] to 1 for an ordinary one.
    longest: f32,
    frame: u64,
    /// The pages this picture lacks, or has too coarse, the most wanted first.
    pub(crate) wants: Vec<Want>,
    /// Every nth page is never made, for tests of late ground.
    lose: Option<u32>,
}

/// Pages of a level that a land has.
fn pages(land: &Land, level: u8) -> usize {
    let side = PageKey { level, x: 0, z: 0 }.side();
    let along = |cells: i32| usize::try_from((cells + side - 1) / side).unwrap_or(1);
    let [wide, deep] = land.cells();
    along(wide) * along(deep)
}

/// Pages of a land there is room for: near ones and painted ones. Each has heights besides.
pub(crate) fn sizes(land: &Land) -> [usize; 2] {
    let far: usize = (1..=land.top()).map(|level| pages(land, level)).sum();
    [pages(land, 0).min(LAYERS), far.min(PAINTED)]
}

/// The most pages of one level nearer to an eye than so many of their sides, wherever it stands.
fn most_within(sides: f32) -> usize {
    // It stands in one of eight by eight parts of a page, at most half a part's diagonal from the
    // part's middle. The parts of one quarter are those of the others, turned over.
    const PART: f32 = 1.0 / 8.0;
    /// Pages along a line to count, for the longest lens.
    const FAR: i32 = 12;
    let reach = sides + PART * std::f32::consts::FRAC_1_SQRT_2;
    let within = |at: [f32; 2]| {
        let away = |page: i32, at: f32| (whole(page) - at).max(at - whole(page + 1)).max(0.0);
        let along = || -FAR..=FAR;
        let pages =
            along().flat_map(|z| along().map(move |x| away(x, at[0]).hypot(away(z, at[1]))));
        pages.filter(|&away| away < reach).count()
    };
    let parts = || (0..4).map(|part| (whole(part) + 0.5) * PART);
    let all = parts().flat_map(|z| parts().map(move |x| within([x, z])));
    all.max().unwrap_or(0)
}

/// The longest lens through which all the pages an eye wants have room, wherever it stands.
fn longest(land: &Land) -> f32 {
    let [near, painted] = sizes(land);
    let fits = |lens: &f32| {
        let most = most_within(RING / (whole(2 * PATCH) * AHEAD * lens));
        let wanted = |level| pages(land, level).min(most);
        wanted(0) <= near && (1..=land.top()).map(wanted).sum::<usize>() <= painted
    };
    let steps = (0..).map(|step| LONGEST + whole(step) / 64.0);
    let mut lenses = steps.take_while(|lens| *lens < 1.0);
    lenses.find(fits).unwrap_or(1.0)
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
        let room = sizes(&land);
        let [near, painted] = room.map(free);
        Self {
            top: land.top(),
            longest: longest(&land),
            land,
            held: HashMap::new(),
            free: Layers { near, painted },
            room,
            frame: 1,
            wants: Vec::new(),
            lose: None,
        }
    }

    /// An eye that looks through a lens, or as long a one as there is room to hold the ground for.
    pub(crate) fn eye(&self, at: [f32; 2], lens: f32) -> Eye {
        let lens = lens.clamp(self.longest, 1.0);
        Eye { at, lens }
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
        let free = |free: &mut Layers| {
            if near {
                &mut free.near
            } else {
                &mut free.painted
            }
            .pop()
        };
        let picture = free(&mut self.free).or_else(|| {
            self.evict(near)?;
            free(&mut self.free)
        })?;
        self.held.insert(
            key,
            Held {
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
                slides: slides(&page.heights),
            },
        );
        Some(Send {
            heights: self.heights(key, picture),
            near: near.then_some(picture),
            page,
        })
    }

    /// Where a page's heights are: those of near pages first, and then those of painted ones.
    fn heights(&self, key: PageKey, picture: u32) -> u32 {
        picture
            + if key.level == 0 {
                0
            } else {
                number(self.room[0])
            }
    }

    /// Give up the near or the painted page that was wanted longest ago, unless the last picture
    /// wanted it. It wanted no more than there is room for, so what it lacks finds a layer.
    fn evict(&mut self, near: bool) -> Option<()> {
        let old = self
            .held
            .iter()
            .filter(|(key, held)| (key.level == 0) == near && held.used < self.frame)
            .min_by_key(|(key, held)| (held.used, **key))
            .map(|(key, _)| *key)?;
        let picture = self.held.remove(&old)?.picture;
        if near {
            self.free.near.push(picture);
        } else {
            self.free.painted.push(picture);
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
        out.lying.clear();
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
            let mut lying = Lying {
                patch: *patch,
                bounds,
                slides: self.slides(patch),
            };
            for side in self.ends(patch) {
                let mut wall = square;
                wall.picture[3] = side;
                let foot = [0, 1].map(|axis| self.at(axis, patch.corner[axis]));
                let foot = [foot[0], floor, foot[1]];
                let down = ShadowBounds::new(foot, foot).map_or(bounds, |foot| foot.union(bounds));
                out.walls.push((wall, down));
                lying.bounds = down;
            }
            out.lying.push(lying);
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
            lens: eye.lens * AHEAD,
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
        let mut keys: Vec<_> = keys.into_iter().map(|key| (away(key), key)).collect();
        // The coarse before the fine, and what is near before what is far.
        keys.sort_by(|(a, one), (b, other)| other.level.cmp(&one.level).then(a.total_cmp(b)));
        let mut room = self.room;
        let mut soft = Vec::new();
        self.wants.clear();
        for (away, key) in keys {
            // No lens makes a land of up to 4,096 cells want more. Of a larger one the farthest pages
            // are never asked for, because one that finds no room would be made again for ever.
            let room = &mut room[usize::from(key.level > 0)];
            if *room == 0 {
                continue;
            }
            *room -= 1;
            let Some(held) = self.held.get_mut(&key) else {
                if !self.lost(key) {
                    self.wants.push(Want { key, density: 1 });
                }
                continue;
            };
            held.used = self.frame;
            let source = held.source.as_ref().map_or(0, |(density, _)| *density);
            if held.density.max(source) < SHARP {
                soft.push((away, key));
            }
        }
        // First whatever has nothing, and then what is near.
        soft.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let density = SHARP;
        self.wants
            .extend(soft.into_iter().map(|(_, key)| Want { key, density }));
    }

    /// How far a vertex of a patch slides in all, at the most, in metres.
    fn slides(&self, patch: &Patch) -> f32 {
        if patch.level == self.top {
            return 0.0;
        }
        let height = self
            .held
            .get(&patch.page())
            .map_or(f32::INFINITY, |held| held.slides[quarter(patch)]);
        // One cell of its own along the ground, corner to corner at the most.
        let along = std::f32::consts::SQRT_2 * float(self.land.cell()) * whole(1 << patch.level);
        along.hypot(height)
    }

    fn square(&self, patch: &Patch) -> Option<(Square, ShadowBounds)> {
        let key = patch.page();
        let held = self.held.get(&key)?;
        let over = self.held.get(&key.above()).filter(|_| key.level < self.top);
        let corner = key.corner();
        let [low, high] = held.ranges[quarter(patch)];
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
                    self.heights(key, held.picture),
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

/// Which quarter of its page a patch is.
fn quarter(patch: &Patch) -> usize {
    let corner = patch.page().corner();
    usize::from(patch.corner[0] > corner[0]) + 2 * usize::from(patch.corner[1] > corner[1])
}

/// The most height between an odd vertex and the even one it slides onto, in each quarter of a page
/// with its edges.
fn slides(heights: &[f32]) -> [f32; 4] {
    let side = usize::try_from(Page::SIDE).unwrap_or(0);
    let [patch, edge] = [PATCH, Page::EDGE].map(|cells| cells.unsigned_abs() as usize);
    std::array::from_fn(|quarter| {
        let along = |high: usize| (0..=patch).map(move |at| edge + high * patch + at);
        let rows = along(quarter >> 1).flat_map(|z| along(quarter & 1).map(move |x| (x, z)));
        rows.map(|(x, z)| (heights[z * side + x] - heights[(z & !1) * side + (x & !1)]).abs())
            .fold(0.0, f32::max)
    })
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

    fn flat(cells: [i32; 2]) -> Arc<Land> {
        let level = Box::new(|_: Number, _: Number| Number::ZERO);
        let (one, soils) = (Number::ONE, vec![Soil::default()]);
        let land = Land::new(cells, one, [Number::ZERO; 2], Heights::Rule(level), soils);
        Arc::new(land.expect("land"))
    }

    /// A page as a maker hands it over, with nothing on it.
    fn blank(want: Want) -> Page {
        let side = usize::try_from(Page::SIDE).unwrap();
        let paint = Paint {
            side: Paint::side(want.density),
            texels: Vec::new(),
        };
        Page {
            key: want.key,
            heights: vec![0.0; side * side],
            range: [0.0; 2],
            soils: Vec::new(),
            paint: (want.key.level > 0).then_some(paint),
        }
    }

    #[test]
    fn a_still_camera_has_all_its_ground_through_any_lens() {
        for cells in [64, 1_024, 1_088, 1_280, 1_536, 2_048, 4_096] {
            let mut pages = Pages::new(flat([cells; 2]));
            let mut drawn = Drawn::default();
            // It goes from place to place with all it held before, some of them off the land.
            for (place, lens) in (0..24).zip([1.0, 0.7, 0.4, 0.31, 0.25, 0.1].into_iter().cycle()) {
                let [x, z] = [place * 547, place * 911 + 300].map(|at| whole(at % (cells + 90)));
                let eye = pages.eye([x - 40.3, z - 40.8], lens);
                let mut pictures = 0;
                loop {
                    pages.draw(eye, Some(1.0 / 60.0), &mut drawn);
                    if pages.wants.is_empty() {
                        break;
                    }
                    pictures += 1;
                    let still = pages.wants.len();
                    assert!(
                        pictures < 40,
                        "{cells} cells, {eye:?}: {still} pages wanted"
                    );
                    for want in pages.wants.clone().into_iter().take(20) {
                        pages.accept(want, blank(want));
                    }
                    pages.paint(usize::MAX);
                    pages.submitted();
                }
                pages.draw(eye, None, &mut drawn);
                let late = drawn.selection.cones.len();
                assert_eq!(late, 0, "{cells} cells, {eye:?}: some is late for ever");
            }
        }
    }

    #[test]
    fn a_kilometre_is_held_whole_and_a_larger_land_as_far_as_there_is_room() {
        let through = |cells| Pages::new(flat([cells; 2])).longest;
        assert!((through(1_024) - LONGEST).abs() < f32::EPSILON);
        // Two kilometres are drawn as finely through a lens of 47 degrees as through a longer one.
        assert!((0.7..0.8).contains(&through(2_048)));
    }

    #[test]
    fn a_land_too_large_for_its_pages_asks_for_no_more_than_have_room() {
        let mut pages = Pages::new(flat([16_384; 2]));
        let mut drawn = Drawn::default();
        let eye = pages.eye([8_000.0, 7_100.0], 0.25);
        for _ in 0..3 {
            pages.draw(eye, None, &mut drawn);
            for want in pages.wants.clone() {
                pages.accept(want, blank(want));
            }
            pages.paint(usize::MAX);
            pages.submitted();
        }
        assert_eq!(pages.wants, []);
        assert!(!drawn.squares.is_empty());
    }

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
