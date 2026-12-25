//! The polygons people walk on, joined across tiles: where a point stands, and where a step along
//! the ground ends.

use std::sync::Arc;

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    Lead, NavAgent, NavTile, PolyRef,
    agent::Grid,
    mesh::{Loaded, SideEdge, overlap},
    n,
    query::{closest_on_segment, cross2, flat_distance_squared},
    table::Table,
};

/// A tile with what the ground asks of it worked out, so that it is worked out once.
#[derive(Clone)]
pub struct MadeTile(Arc<Loaded>);

impl MadeTile {
    /// Make a tile ready for the ground of a nav agent.
    pub fn new(agent: &NavAgent, tile: NavTile) -> Self {
        Self(Arc::new(Loaded::new(tile, &Grid::new(agent))))
    }

    /// The tile.
    pub fn tile(&self) -> &NavTile {
        &self.0.tile
    }
}

/// Somebody this near a place is at it.
pub(crate) const NEAR: Number = Number::literal(1.0 / 1_024.0);

/// A place on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// The point, at the ground's height.
    pub at: Vector3,
    /// The polygon it lies on.
    pub poly: PolyRef,
}

/// The ground of a circle, from [`Ground::around`].
#[derive(Debug, Clone)]
pub struct Around {
    middle: Vector3,
    /// The square of the circle's radius.
    within: Number,
    polygons: Vec<PolyRef>,
    /// Twice the area of each polygon, and their sum.
    areas: Vec<Number>,
    total: Number,
}

impl Around {
    fn has(&self, point: Vector3) -> bool {
        flat_distance_squared(point, self.middle) <= self.within
    }
}

/// A piece of a polygon's edge, with the inside on its left going from `a` to `b`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub(crate) a: Vector3,
    pub(crate) b: Vector3,
    pub(crate) to: Beyond,
}

/// What lies past an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Beyond {
    /// No ground: a wall, a drop or a step too high.
    Nothing,
    /// A polygon of the same tile.
    Here(u16),
    /// A polygon of the tile on a side.
    Side(u8, u16),
}

/// The tile on each side of one: -x, +z, +x and -z.
const SIDES: [[i32; 2]; 4] = [[-1, 0], [0, 1], [1, 0], [0, -1]];

pub(crate) fn beside(tile: [i32; 2], side: usize) -> [i32; 2] {
    let [x, z] = SIDES[side & 3];
    [tile[0].saturating_add(x), tile[1].saturating_add(z)]
}

/// One tile's polygons with their edges cut where the neighbours' ground begins and ends.
pub(crate) struct Part {
    pub(crate) loaded: Arc<Loaded>,
    edges: Vec<Edge>,
    /// The end of each polygon's run of edges.
    ends: Vec<u32>,
}

impl Part {
    fn new(loaded: &Arc<Loaded>, sides: [Option<&Loaded>; 4], grid: &Grid) -> Self {
        let mut part = Self {
            loaded: Arc::clone(loaded),
            edges: Vec::new(),
            ends: Vec::new(),
        };
        let mut pieces = Vec::new();
        for (index, polygon) in loaded.tile.polygons.iter().enumerate() {
            let first = part.edges.len();
            let count = usize::from(polygon.count);
            for e in 0..count {
                let a = loaded.world[usize::from(polygon.vertices[e])];
                let b = loaded.world[usize::from(polygon.vertices[(e + 1) % count])];
                if let Some(inner) = polygon.inner_neighbor(e) {
                    let to = Beyond::Here(inner);
                    part.edges.push(Edge { a, b, to });
                    continue;
                }
                pieces.clear();
                let side = polygon.portal_side(e);
                if let Some((side, beyond)) = side.and_then(|side| Some((side, sides[side]?))) {
                    let mine =
                        |s: &&SideEdge| usize::from(s.poly) == index && usize::from(s.edge) == e;
                    if let Some(mine) = loaded.sides[side].iter().find(mine) {
                        for theirs in &beyond.sides[(side + 2) % 4] {
                            if let Some((from, to)) = overlap(grid, *mine, *theirs) {
                                let side = u8::try_from(side).unwrap_or(0);
                                pieces.push((from, to, Beyond::Side(side, theirs.poly)));
                            }
                        }
                    }
                }
                pieces.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(core::cmp::Ordering::Equal));
                let mut from = Number::ZERO;
                let mut push = |from: Number, to: Number, beyond: Beyond| {
                    let point = |t: Number| {
                        if t == Number::ZERO {
                            a
                        } else if t == Number::ONE {
                            b
                        } else {
                            a + (b - a) * t
                        }
                    };
                    part.edges.push(Edge {
                        a: point(from),
                        b: point(to),
                        to: beyond,
                    });
                };
                for &(start, end, to) in &pieces {
                    if start > from {
                        push(from, start, Beyond::Nothing);
                    }
                    push(start, end, to);
                    from = from.max(end);
                }
                if from < Number::ONE {
                    push(from, Number::ONE, Beyond::Nothing);
                }
            }
            if !loaded.anticlockwise[index] {
                part.edges[first..].reverse();
                for edge in &mut part.edges[first..] {
                    (edge.a, edge.b) = (edge.b, edge.a);
                }
            }
            part.ends
                .push(u32::try_from(part.edges.len()).unwrap_or(u32::MAX));
        }
        part
    }

    /// How many polygons there are.
    pub(crate) fn count(&self) -> usize {
        self.ends.len()
    }

    /// The edges of a polygon, cut where the ground beyond them begins and ends.
    pub(crate) fn edges(&self, poly: usize) -> &[Edge] {
        let first = poly.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.edges[first as usize..self.ends[poly] as usize]
    }

    /// Whether a point is over a polygon.
    fn over(&self, poly: usize, at: Vector3) -> bool {
        self.edges(poly)
            .iter()
            .all(|edge| cross2(edge.a, edge.b, at) >= Number::ZERO)
    }

    /// The polygon's corners.
    fn corners(&self, poly: usize) -> Vec<Vector3> {
        let polygon = &self.loaded.tile.polygons[poly];
        crate::mesh::corners(&self.loaded, polygon).collect()
    }

    /// A point of a polygon for three numbers from zero up to one, all as likely.
    fn random(&self, poly: usize, [pick, along, across]: [Number; 3]) -> Vector3 {
        let corners = self.corners(poly);
        let area = |i: usize| cross2(corners[0], corners[i - 1], corners[i]).abs();
        let total = (2..corners.len()).fold(Number::ZERO, |sum, i| sum + area(i));
        let mut left = pick * total;
        let mut i = 2;
        while i + 1 < corners.len() && left >= area(i) {
            left = left - area(i);
            i += 1;
        }
        let along = along.sqrt();
        let [u, v] = [along * (Number::ONE - across), along * across];
        corners[0] + (corners[i - 1] - corners[0]) * u + (corners[i] - corners[0]) * v
    }

    /// The polygon's height at a point over it.
    fn height(&self, poly: usize, at: Vector3) -> Number {
        let polygon = &self.loaded.tile.polygons[poly];
        let corner = |index: usize| self.loaded.world[usize::from(polygon.vertices[index])];
        let mut best = (Number::ZERO, corner(0).y);
        for i in 1..usize::from(polygon.count) - 1 {
            let (a, b, c) = (corner(0), corner(i), corner(i + 1));
            let area = cross2(a, b, c);
            if area == Number::ZERO {
                continue;
            }
            let u = cross2(b, c, at) / area;
            let v = cross2(c, a, at) / area;
            let w = Number::ONE - u - v;
            let inside = u.min(v).min(w);
            let [u, v, w] = [u, v, w].map(|part| part.clamp(Number::ZERO, Number::ONE));
            let y = (a.y * u + b.y * v + c.y * w) / (u + v + w);
            if i == 1 || inside > best.0 {
                best = (inside, y);
            }
            if inside >= Number::ZERO {
                break;
            }
        }
        best.1
    }
}

/// Whether a place is on an edge.
fn touches(edge: &Edge, at: Vector3) -> bool {
    let near = NEAR * NEAR;
    let off = cross2(edge.a, edge.b, at);
    if off * off >= flat_distance_squared(edge.a, edge.b) * near {
        return false;
    }
    let (_, on) = closest_on_segment(edge.a, edge.b, at);
    flat_distance_squared(on, at) < near
}

/// The ground of one nav agent as far as its tiles are made: where a point stands, what is joined to
/// what, and where a step ends. It holds no state of its own. The same tiles give the same answers.
#[derive(Clone)]
pub struct Ground {
    agent: NavAgent,
    grid: Grid,
    at: Table<[i32; 2]>,
    parts: Vec<Arc<Part>>,
    /// Which run of joined polygons each polygon belongs to, part after part.
    islands: Vec<u32>,
    /// Where each part's polygons begin in `islands`.
    firsts: Vec<u32>,
    /// The lowest and highest tile either way.
    reach: Option<[[i32; 2]; 2]>,
}

impl Ground {
    /// No ground yet.
    pub fn new(agent: NavAgent) -> Self {
        Self {
            grid: Grid::new(&agent),
            agent,
            at: Table::default(),
            parts: Vec::new(),
            islands: Vec::new(),
            firsts: Vec::new(),
            reach: None,
        }
    }

    /// Whose ground it is.
    pub fn agent(&self) -> &NavAgent {
        &self.agent
    }

    pub(crate) fn part(&self, tile: [i32; 2]) -> Option<&Part> {
        self.at.get(tile).map(|index| &*self.parts[index])
    }

    /// The tile made at a place on the grid.
    pub fn tile(&self, tile: [i32; 2]) -> Option<&NavTile> {
        self.part(tile).map(|part| &part.loaded.tile)
    }

    /// Put tiles in, in place of the ones that stood there, and join them to their neighbours.
    pub fn put(&mut self, tiles: &[MadeTile]) {
        let mut touched: Vec<[i32; 2]> = Vec::with_capacity(5 * tiles.len());
        for MadeTile(loaded) in tiles {
            let coord = loaded.tile.coord;
            let part = Arc::new(Part {
                loaded: Arc::clone(loaded),
                edges: Vec::new(),
                ends: Vec::new(),
            });
            if let Some(index) = self.at.get(coord) {
                self.parts[index] = part;
            } else {
                self.at.put(coord, self.parts.len());
                self.parts.push(part);
            }
            touched.push(coord);
            touched.extend((0..4).map(|side| beside(coord, side)));
            let [low, high] = self.reach.unwrap_or([coord; 2]);
            self.reach = Some([
                [low[0].min(coord[0]), low[1].min(coord[1])],
                [high[0].max(coord[0]), high[1].max(coord[1])],
            ]);
        }
        touched.sort_unstable();
        touched.dedup();
        for coord in touched {
            let Some(index) = self.at.get(coord) else {
                continue;
            };
            let sides =
                [0, 1, 2, 3].map(|side| self.part(beside(coord, side)).map(|part| &*part.loaded));
            self.parts[index] = Arc::new(Part::new(&self.parts[index].loaded, sides, &self.grid));
        }
        self.find_islands();
    }

    fn find_islands(&mut self) {
        const NONE: u32 = u32::MAX;
        self.firsts.clear();
        let mut count = 0;
        for part in &self.parts {
            self.firsts.push(count);
            count += u32::try_from(part.ends.len()).unwrap_or(0);
        }
        self.islands.clear();
        self.islands.resize(count as usize, NONE);
        let mut queue = Vec::new();
        let mut island = 0;
        for start in 0..self.parts.len() {
            for poly in 0..self.parts[start].ends.len() {
                let first = self.firsts[start] as usize + poly;
                if self.islands[first] != NONE {
                    continue;
                }
                self.islands[first] = island;
                queue.push((start, poly));
                while let Some((at, poly)) = queue.pop() {
                    let part = &self.parts[at];
                    for edge in part.edges(poly) {
                        let (next, poly) = match edge.to {
                            Beyond::Nothing => continue,
                            Beyond::Here(poly) => (at, usize::from(poly)),
                            Beyond::Side(side, poly) => {
                                let tile = beside(part.loaded.tile.coord, usize::from(side));
                                let Some(next) = self.at.get(tile) else {
                                    continue;
                                };
                                (next, usize::from(poly))
                            }
                        };
                        let slot = &mut self.islands[self.firsts[next] as usize + poly];
                        if *slot == NONE {
                            *slot = island;
                            queue.push((next, poly));
                        }
                    }
                }
                island += 1;
            }
        }
    }

    /// The nav gate whose ground a polygon is, if it is one's.
    pub fn gate(&self, poly: PolyRef) -> Option<u16> {
        let part = self.part(poly.tile)?;
        part.loaded.tile.polygons.get(usize::from(poly.poly))?.gate
    }

    /// The same ground with these nav gates walled up: their ground is joined to nothing. `None` when none of its ground is one of theirs. The gates are in ascending order.
    #[must_use]
    pub fn walled(&self, gates: &[u16]) -> Option<Self> {
        let shut = |part: &Part, poly: u16| {
            let polygon = part.loaded.tile.polygons.get(usize::from(poly));
            polygon
                .and_then(|polygon| polygon.gate)
                .is_some_and(|gate| gates.binary_search(&gate).is_ok())
        };
        let mut walled = self.clone();
        let mut any = false;
        for (index, part) in self.parts.iter().enumerate() {
            let sides = [0, 1, 2, 3].map(|side| self.part(beside(part.loaded.tile.coord, side)));
            let into = |edge: &Edge| match edge.to {
                Beyond::Nothing => false,
                Beyond::Here(poly) => shut(part, poly),
                Beyond::Side(side, poly) => {
                    sides[usize::from(side)].is_some_and(|part| shut(part, poly))
                }
            };
            let from = |poly: usize| shut(part, u16::try_from(poly).unwrap_or(u16::MAX));
            if !part.edges.iter().any(into) && !(0..part.count()).any(from) {
                continue;
            }
            any = true;
            let mut edges = part.edges.clone();
            let mut first = 0;
            for (poly, &end) in part.ends.iter().enumerate() {
                for edge in &mut edges[first as usize..end as usize] {
                    if from(poly) || into(edge) {
                        edge.to = Beyond::Nothing;
                    }
                }
                first = end;
            }
            walled.parts[index] = Arc::new(Part {
                loaded: Arc::clone(&part.loaded),
                edges,
                ends: part.ends.clone(),
            });
        }
        any.then(|| {
            walled.find_islands();
            walled
        })
    }

    /// The number of the run of joined polygons that one belongs to, if it stands. Two polygons with
    /// one number are joined. The number itself means something only until the ground changes.
    pub fn island(&self, poly: PolyRef) -> Option<u32> {
        let index = self.at.get(poly.tile)?;
        let poly = usize::from(poly.poly);
        (poly < self.parts[index].ends.len())
            .then(|| self.islands[self.firsts[index] as usize + poly])
    }

    /// The islands that a polygon opens onto: its own, or, where it is the ground of one of the gates that
    /// this ground has walled up, all those on every side of that. `open` is the same ground with those
    /// gates open, and they are in ascending order.
    pub fn islands_at(&self, open: &Self, poly: PolyRef, gates: &[u16]) -> Vec<u32> {
        let mut islands = Vec::new();
        let mut seen = vec![poly];
        let mut next = 0;
        while let Some(&poly) = seen.get(next) {
            next += 1;
            let shut = |gate: u16| gates.binary_search(&gate).is_ok();
            if !open.gate(poly).is_some_and(shut) {
                islands.extend(self.island(poly));
                continue;
            }
            let part = open.part(poly.tile).filter(|_| open.has(poly));
            let edges = part.map_or(&[][..], |part| part.edges(usize::from(poly.poly)));
            for beyond in edges
                .iter()
                .filter_map(|edge| Self::past(poly.tile, edge.to))
            {
                if !seen.contains(&beyond) {
                    seen.push(beyond);
                }
            }
        }
        islands
    }

    pub(crate) fn has(&self, poly: PolyRef) -> bool {
        self.part(poly.tile)
            .is_some_and(|part| usize::from(poly.poly) < part.ends.len())
    }

    /// The polygon past an edge of one of this tile's.
    pub(crate) fn past(tile: [i32; 2], beyond: Beyond) -> Option<PolyRef> {
        match beyond {
            Beyond::Nothing => None,
            Beyond::Here(poly) => Some(PolyRef { tile, poly }),
            Beyond::Side(side, poly) => Some(PolyRef {
                tile: beside(tile, usize::from(side)),
                poly,
            }),
        }
    }

    /// The polygons a spot is in: its own, and at a side or a corner of it those that meet it there.
    pub(crate) fn touching(&self, spot: Spot) -> impl Iterator<Item = PolyRef> {
        let mut found = [spot.poly; 8];
        let mut count = 1;
        let mut next = 0;
        while next < count {
            let poly = found[next];
            next += 1;
            let edges = self.part(poly.tile).filter(|_| self.has(poly));
            let edges = edges.map_or(&[][..], |part| part.edges(usize::from(poly.poly)));
            for edge in edges {
                if touches(edge, spot.at)
                    && let Some(beyond) = Self::past(poly.tile, edge.to)
                    && count < found.len()
                    && !found[..count].contains(&beyond)
                    && self.has(beyond)
                {
                    found[count] = beyond;
                    count += 1;
                }
            }
        }
        found.into_iter().take(count)
    }

    /// The middle of a polygon's corners.
    pub(crate) fn middle(&self, poly: PolyRef) -> Option<Vector3> {
        let part = self.part(poly.tile)?;
        let polygon = part.loaded.tile.polygons.get(usize::from(poly.poly))?;
        let count = usize::from(polygon.count);
        let sum = polygon.vertices[..count]
            .iter()
            .fold(Vector3::ZERO, |sum, &v| {
                sum + part.loaded.world[usize::from(v)]
            });
        Some(sum / n(i32::from(polygon.count)))
    }

    /// The ground nearest a point, if there is any no farther across than `reach` nor above or below
    /// than `rise`. `keep` says which islands count. A height that is climbed in one step does not make
    /// it farther: beside a stair the ground is as high as the step, and he who stands there below it
    /// is on it all the same.
    pub fn nearest(
        &self,
        point: Vector3,
        [reach, rise]: [Number; 2],
        keep: impl Fn(u32) -> bool,
    ) -> Option<Spot> {
        self.closest(point, [reach, rise], Number::ONE, keep)
    }

    /// The ground nearest a point however far off, for whoever wants to be as near it as he can. A
    /// metre up or down counts as a quarter of one across, so that a bell on a roof brings him
    /// under it.
    pub fn toward(&self, point: Vector3, keep: impl Fn(u32) -> bool) -> Option<Spot> {
        let mut reach = self.agent.tile_size();
        let everywhere = n(2 * thrum_sim3d::DOMAIN_BOUND);
        loop {
            let rise = n(4) * reach;
            let spot = self.closest(point, [reach, rise], Number::literal(0.0625), &keep);
            if spot.is_some() || reach > everywhere {
                return spot;
            }
            reach = reach * n(4);
        }
    }

    fn closest(
        &self,
        point: Vector3,
        [reach, rise]: [Number; 2],
        steepness: Number,
        keep: impl Fn(u32) -> bool,
    ) -> Option<Spot> {
        let [first, last] = self.reach?;
        let climbed = |up: Number| (up.abs() - self.agent.step_height).max(Number::ZERO);
        let low = self.agent.tile_of(point.x - reach, point.z - reach);
        let high = self.agent.tile_of(point.x + reach, point.z + reach);
        let mut best: Option<(Number, Spot)> = None;
        for x in low[0].max(first[0])..=high[0].min(last[0]) {
            for z in low[1].max(first[1])..=high[1].min(last[1]) {
                let tile = [x, z];
                let Some(index) = self.at.get(tile) else {
                    continue;
                };
                let part = &self.parts[index];
                let islands = &self.islands[self.firsts[index] as usize..];
                for poly in 0..part.ends.len() {
                    let [min, max] = part.loaded.bounds[poly];
                    let gap = |low: Number, high: Number, at: Number| {
                        (low - at).max(at - high).max(Number::ZERO)
                    };
                    let [x, y, z] = [
                        gap(min.x, max.x, point.x),
                        gap(min.y, max.y, point.y),
                        gap(min.z, max.z, point.z),
                    ];
                    let least = x * x + z * z + climbed(y) * climbed(y) * steepness;
                    if x > reach
                        || z > reach
                        || y > rise
                        || best.is_some_and(|(distance, _)| least >= distance)
                        || !keep(islands[poly])
                    {
                        continue;
                    }
                    let spot = Self::on(part, tile, poly, point);
                    let gap = spot.at - point;
                    let across = gap.x * gap.x + gap.z * gap.z;
                    if gap.y.abs() > rise || across > reach * reach {
                        continue;
                    }
                    let up = climbed(gap.y);
                    let distance = across + up * up * steepness;
                    if best.is_none_or(|(least, _)| distance < least) {
                        best = Some((distance, spot));
                    }
                }
            }
        }
        best.map(|(_, spot)| spot)
    }

    /// A place near a spot, joined to it by ground that comes within `within` of it across the
    /// ground, with every such place as likely as another. `draw` gives numbers from zero up to one.
    pub fn somewhere(
        &self,
        near: Spot,
        within: Number,
        mut draw: impl FnMut() -> Number,
    ) -> Vector3 {
        let around = self.around(near, near.at, within);
        self.pick(&around, &mut draw).unwrap_or(near.at)
    }

    /// The ground inside a circle that is joined to a spot without leaving it.
    pub fn around(&self, from: Spot, middle: Vector3, within: Number) -> Around {
        let mut around = Around {
            middle,
            within: within * within,
            polygons: vec![from.poly],
            areas: Vec::new(),
            total: Number::ZERO,
        };
        let mut next = 0;
        while let Some(&poly) = around.polygons.get(next) {
            next += 1;
            let Some(part) = self.part(poly.tile) else {
                around.areas.push(Number::ZERO);
                continue;
            };
            let corners = part.corners(usize::from(poly.poly));
            let area = (2..corners.len()).fold(Number::ZERO, |sum, i| {
                sum + cross2(corners[0], corners[i - 1], corners[i]).abs()
            });
            around.areas.push(area);
            around.total = around.total + area;
            for edge in part.edges(usize::from(poly.poly)) {
                let (_, on) = closest_on_segment(edge.a, edge.b, middle);
                if let Some(beyond) = Self::past(poly.tile, edge.to)
                    && around.has(on)
                    && self.has(beyond)
                    && !around.polygons.contains(&beyond)
                {
                    around.polygons.push(beyond);
                }
            }
        }
        around
    }

    /// Any place of what is around, as likely as another. `draw` gives numbers from zero up to one.
    /// There is none when hardly any of its polygons' ground lies in the circle.
    pub fn pick(&self, around: &Around, draw: &mut impl FnMut() -> Number) -> Option<Vector3> {
        for _ in 0..32 {
            let mut left = draw() * around.total;
            let index = around.areas.iter().position(|&area| {
                left = left - area;
                left < Number::ZERO
            });
            let poly = around.polygons[index.unwrap_or(0)];
            let Some(part) = self.part(poly.tile) else {
                continue;
            };
            let point = part.random(usize::from(poly.poly), [draw(), draw(), draw()]);
            if around.has(point) {
                return Some(point);
            }
        }
        None
    }

    /// The point of a polygon nearest another across the ground.
    fn on(part: &Part, tile: [i32; 2], poly: usize, point: Vector3) -> Spot {
        let at = if part.over(poly, point) {
            point
        } else {
            let mut best = (Number::ZERO, point);
            for (index, edge) in part.edges(poly).iter().enumerate() {
                let (_, on) = closest_on_segment(edge.a, edge.b, point);
                let distance = flat_distance_squared(on, point);
                if index == 0 || distance < best.0 {
                    best = (distance, on);
                }
            }
            best.1
        };
        Spot {
            at: Vector3::new(at.x, part.height(poly, at), at.z),
            poly: PolyRef {
                tile,
                poly: u16::try_from(poly).unwrap_or(u16::MAX),
            },
        }
    }

    /// Go along the ground from a spot towards a point, across every edge with ground beyond it and
    /// along the others, to the nearest place that can be reached without leaving the way there.
    pub fn slide(&self, from: Spot, to: Vector3) -> Spot {
        let slack = self.agent.cell_size() / n(16);
        if !self.has(from.poly) {
            return from;
        }
        let middle = (from.at + to) * Number::literal(0.5);
        let half = flat_distance_squared(from.at, to).sqrt() * Number::literal(0.5) + slack;
        let near = |edge: &Edge| {
            let (_, on) = closest_on_segment(edge.a, edge.b, middle);
            flat_distance_squared(on, middle) <= half * half
        };
        // A step crosses a few polygons. The list says which have been looked at.
        let mut seen = vec![from.poly];
        let mut next = 0;
        let mut best: Option<(Number, Spot)> = None;
        while let Some(&poly) = seen.get(next) {
            next += 1;
            let Some(part) = self.part(poly.tile) else {
                continue;
            };
            let index = usize::from(poly.poly);
            if part.over(index, to) {
                return Spot {
                    at: Vector3::new(to.x, part.height(index, to), to.z),
                    poly,
                };
            }
            for edge in part.edges(index).iter().filter(|edge| near(edge)) {
                if let Some(beyond) = Self::past(poly.tile, edge.to)
                    && self.has(beyond)
                    && seen.len() < 64
                    && !seen.contains(&beyond)
                {
                    seen.push(beyond);
                }
                // An edge with ground beyond it counts too, for a point that rounding has put
                // between two polygons.
                let (_, on) = closest_on_segment(edge.a, edge.b, to);
                let distance = flat_distance_squared(on, to);
                if best.is_none_or(|(least, _)| distance < least) {
                    best = Some((distance, Spot { at: on, poly }));
                }
            }
        }
        let Spot { at, poly } = best.map_or(from, |(_, spot)| spot);
        let height = self
            .part(poly.tile)
            .map_or(at.y, |part| part.height(usize::from(poly.poly), at));
        Spot {
            at: Vector3::new(at.x, height, at.z),
            poly,
        }
    }

    /// How far the ground goes on in a straight line from a spot towards a point: the point itself, or
    /// where a wall or an edge ends it.
    pub fn straight(&self, from: Spot, to: Vector3) -> Spot {
        let mut poly = from.poly;
        let mut gone = Number::ZERO;
        let along = |part: Number| from.at + (to - from.at) * part;
        let same = Number::literal(0.0001);
        for _ in 0..64 {
            let Some(part) = self.part(poly.tile).filter(|_| self.has(poly)) else {
                break;
            };
            let index = usize::from(poly.poly);
            if part.over(index, to) {
                gone = Number::ONE;
                break;
            }
            // The line leaves by the first side it comes to the far side of. A side may be in pieces,
            // so the piece nearest to where it crosses is meant.
            let mut best: Option<(Number, Number, Beyond)> = None;
            for edge in part.edges(index) {
                let [here, there] = [from.at, to].map(|at| cross2(edge.a, edge.b, at));
                if there >= Number::ZERO || here <= there {
                    continue;
                }
                let part = (here / (here - there)).max(Number::ZERO);
                let (_, on) = closest_on_segment(edge.a, edge.b, along(part));
                let off = flat_distance_squared(on, along(part));
                let sooner = best.is_none_or(|(least, miss, _)| {
                    part < least - same || part <= least + same && off < miss
                });
                if sooner {
                    best = Some((part, off, edge.to));
                }
            }
            let Some((part, _, beyond)) = best else {
                break;
            };
            gone = gone.max(part.min(Number::ONE));
            match Self::past(poly.tile, beyond).filter(|&next| self.has(next)) {
                Some(next) => poly = next,
                None => break,
            }
        }
        let at = along(gone);
        let height = self
            .part(poly.tile)
            .map_or(at.y, |part| part.height(usize::from(poly.poly), at));
        Spot {
            at: Vector3::new(at.x, height, at.z),
            poly,
        }
    }

    /// How wide the ground is across a way at its narrowest over the next `far` metres, looked at every
    /// half metre and no further than a metre and a half to either side. The way is one long and flat.
    fn width(&self, from: Spot, way: Vector3, far: i32) -> Number {
        let side = Vector3::new(-way.z, Number::ZERO, way.x) * Number::literal(1.5);
        (0..=2 * far).fold(n(3), |least, i| {
            let at = self.straight(from, from.at + way * (n(i) / n(2)));
            let ends = [side, side * n(-1)].map(|side| self.straight(at, at.at + side).at);
            least.min(flat_distance_squared(ends[0], ends[1]).sqrt())
        })
    }

    /// The way on through a place less than `room` wide that somebody comes to within three metres, one
    /// long and flat, or nothing when his way is wider.
    pub fn narrows(&self, from: Spot, lead: Lead, room: Number) -> Option<Vector3> {
        let unit = |to: Vector3| {
            let long = flat_distance_squared(to, Vector3::ZERO).sqrt();
            (long > Number::literal(0.01))
                .then(|| Vector3::new(to.x, Number::ZERO, to.z) * (Number::ONE / long))
        };
        let near = flat_distance_squared(lead.corner, from.at) < n(9);
        let round = lead.after.filter(|_| near).and_then(|after| {
            let corner = self.straight(from, lead.corner);
            let way = unit(after - lead.corner)?;
            (self.width(corner, way, 1) < room).then_some(way)
        });
        round.or_else(|| {
            let way = unit(lead.corner - from.at)?;
            (self.width(from, way, 3) < room).then_some(way)
        })
    }
}
