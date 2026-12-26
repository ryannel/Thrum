use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use smallvec::SmallVec;
use thrum_sim2d::{FixedCollision, Shape};

use crate::{
    Collider2d, Data, Error, Hit, Layer, Layers, Move2d, Num, Rect, Result, SolidLayer, Swept,
    Vec2,
    content::Catalog,
    data::DataWriter,
    made::Made,
    rule::{
        looked::Looked,
        params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    },
    runtime::Requests,
    solid_layer::Feel,
    space::{BodyPath, Filter, Geometry, planar},
    vec2,
};

mod image;
mod tile_collision;
mod tiles;
pub use tiles::{Cell, GlyphSpawn, Mark, Placed, TileSpawn, Tilemap, Tileset};

/// The handle of one piece of a scene's level recipe.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Resource)] struct Gate(Option<LevelPiece>);
/// ```
#[derive(Data, Copy, Eq, PartialOrd, Ord)]
pub struct LevelPiece(pub(crate) u64);

/// What a piece is to a body follows the piece, where it is not what every piece is. It is a bit of
/// the byte that says whether a sheet follows.
const FEEL: u8 = 2;

#[derive(Data, Copy)]
enum SolidPiece {
    Map(u128, Vec2),
    Rect(Rect, Layer),
    Segment(Vec2, Vec2, Layer),
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    id: LevelPiece,
    solid: SolidPiece,
    sheet: Option<Arc<str>>,
    made: Made,
    feel: Feel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Recipe {
    next: u64,
    pieces: Vec<Piece>,
}

impl Recipe {
    /// The line that added a piece.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn made(&self, id: LevelPiece) -> Made {
        let piece = self.pieces.iter().find(|piece| piece.id == id);
        piece.map_or_else(Made::default, |piece| piece.made)
    }

    /// Every piece, with the line that added it.
    #[cfg(feature = "dev")]
    pub(crate) fn made_by(&self) -> impl Iterator<Item = (u64, Made)> + '_ {
        self.pieces.iter().map(|piece| (piece.id.0, piece.made))
    }

    #[cfg(feature = "dev")]
    pub(crate) fn give_makers(&mut self, makers: &std::collections::HashMap<u64, Made>) {
        for piece in &mut self.pieces {
            piece.made = makers.get(&piece.id.0).copied().unwrap_or(piece.made);
        }
    }

    #[cfg(feature = "dev")]
    pub(crate) fn trace_pieces(&self) -> serde_json::Value {
        self.pieces
            .iter()
            .map(|p| {
                (
                    p.id.0.to_string(),
                    serde_json::json!({"solid":p.solid.dev_read(),"sheet":p.sheet.as_deref(),"feel":p.feel.dev_read()}),
                )
            })
            .collect()
    }
    #[cfg(any(
        all(test, feature = "multiplayer"),
        all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )
    ))]
    pub(crate) fn drawn_layers<'a>(
        &'a self,
        tiles: &'a Tileset,
    ) -> impl Iterator<Item = (LevelPiece, DrawnLayer<'a>)> {
        self.pieces.iter().filter_map(|piece| {
            let SolidPiece::Map(map, origin) = piece.solid else {
                return None;
            };
            let sheet = piece.sheet.as_deref().unwrap_or(&tiles.sheet);
            Some((piece.id, DrawnLayer { map, origin, sheet }))
        })
    }
}

#[cfg(any(
    all(test, feature = "multiplayer"),
    all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    )
))]
pub(crate) struct DrawnLayer<'a> {
    pub(crate) map: u128,
    pub(crate) origin: Vec2,
    pub(crate) sheet: &'a str,
}

#[cfg(any(
    all(test, feature = "multiplayer"),
    all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    )
))]
impl DrawnLayer<'_> {
    pub(crate) fn visit(
        &self,
        tiles: &Tileset,
        content: &Catalog,
        mut cell: impl FnMut(&str, &str, Vec2, Num, bool),
    ) {
        let map = &content.tiles[&self.map];
        let (_, height) = map.size();
        for ((x, y), glyph) in map.cells() {
            let Some(tile) = tiles.drawn(glyph) else {
                continue;
            };
            let above = y.checked_sub(1).map(|above| map.glyph_at((x, above)));
            let at = self.origin
                + vec2(
                    Num::from(x) + crate::num(0.5),
                    Num::from(height - y) - crate::num(0.5),
                ) * tiles.size;
            let name = tile.rsplit('/').next().unwrap_or(tile);
            cell(
                self.sheet,
                name,
                at,
                tiles.size,
                above.and_then(|above| tiles.drawn(above)) != Some(tile),
            );
        }
    }
}

impl Recipe {
    #[cfg(feature = "multiplayer")]
    pub(crate) fn same_recipe(&self, other: &Self) -> bool {
        self.next == other.next
            && self.pieces.len() == other.pieces.len()
            && self.pieces.iter().zip(&other.pieces).all(|(left, right)| {
                left.id == right.id
                    && left.sheet == right.sheet
                    && left.solid.same_encoding(&right.solid)
                    && left.feel.same_encoding(&right.feel)
            })
    }

    pub(crate) fn encode(&self, writer: &mut DataWriter<'_, '_>) {
        self.next.write(writer);
        (self.pieces.len() as u64).write(writer);
        for piece in &self.pieces {
            piece.id.write(writer);
            piece.solid.write(writer);
            let (sheet, felt) = (piece.sheet.is_some(), !piece.feel.is_plain());
            (u8::from(sheet) | (u8::from(felt) * FEEL)).write(writer);
            if let Some(sheet) = &piece.sheet {
                (sheet.len() as u64).write(writer);
                writer.digest.bytes(sheet.as_bytes());
            }
            if felt {
                piece.feel.write(writer);
            }
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.pieces.len()
    }

    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn describe_pieces(&self) -> Vec<String> {
        self.pieces
            .iter()
            .map(|piece| format!("{:?}", piece.id))
            .collect()
    }

    pub(crate) fn identity_count(&self) -> u64 {
        self.next
    }

    pub(crate) fn restore_identity_count(&mut self, next: u64) {
        self.next = next;
    }

    pub(crate) fn used(&self) -> bool {
        self.next != 0
    }

    pub(crate) fn leave(&mut self) {
        self.pieces.clear();
    }
}

type PointKey = (u32, u32);
/// A friction and a bounce, as their bits.
type FeelKey = (u32, u32);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SolidKey {
    Map(u128, PointKey),
    Rect(PointKey, PointKey, Layer, FeelKey),
    Segment(PointKey, PointKey, Layer, FeelKey),
}

// History retains this reference beside the recipe. Equality and state
// encoding are owned by the recipe, so rebuilding never changes the world.
#[derive(Clone, Default)]
pub(crate) struct Derived(pub(crate) Arc<Built>);

impl PartialEq for Derived {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    entries: BTreeMap<(usize, Vec<SolidKey>), Weak<Built>>,
    pins: BTreeMap<u64, Vec<Arc<Built>>>,
    builds: u64,
}

impl Cache {
    pub(crate) fn builds(&self) -> u64 {
        self.builds
    }

    pub(crate) fn retain_tick(&mut self, tick: u64, built: &Arc<Built>) {
        let retained = self.pins.entry(tick).or_default();
        if !retained.iter().any(|prior| Arc::ptr_eq(prior, built)) {
            retained.push(Arc::clone(built));
        }
    }

    pub(crate) fn discard_before(&mut self, oldest: u64) {
        while self
            .pins
            .first_key_value()
            .is_some_and(|(&tick, _)| tick < oldest)
        {
            self.pins.pop_first();
        }
    }

    fn build(
        &mut self,
        scene: usize,
        recipe: &Recipe,
        tiles: &Tileset,
        content: &Catalog,
    ) -> Result<Arc<Built>> {
        let point = |p: Vec2| (p.x.0.to_bits(), p.y.0.to_bits());
        let felt = |feel: Feel| (feel.friction.0.to_bits(), feel.bounce.0.to_bits());
        let key = (
            scene,
            recipe
                .pieces
                .iter()
                .map(|piece| match piece.solid {
                    SolidPiece::Map(id, origin) => SolidKey::Map(id, point(origin)),
                    SolidPiece::Rect(rect, layer) => {
                        SolidKey::Rect(point(rect.min), point(rect.max), layer, felt(piece.feel))
                    }
                    SolidPiece::Segment(from, to, layer) => {
                        SolidKey::Segment(point(from), point(to), layer, felt(piece.feel))
                    }
                })
                .collect(),
        );
        if let Some(built) = self.entries.get(&key).and_then(Weak::upgrade) {
            return Ok(built);
        }
        let built = Arc::new(Built::compile(recipe, tiles, content)?);
        self.builds += 1;
        self.entries.retain(|_, cached| cached.strong_count() != 0);
        self.entries.insert(key, Arc::downgrade(&built));
        Ok(built)
    }
}

#[derive(Clone, Copy)]
struct Fixed {
    shape: Shape,
    layer: Layer,
    feel: Feel,
    one_way: bool,
    tiles: Option<TileSpan>,
}

impl Fixed {
    fn is_solid_tile(self) -> bool {
        self.tiles.is_some() && !self.one_way
    }
}

#[derive(Clone, Copy)]
struct TileSpan {
    first: Cell,
    count: u32,
    size: Num,
    origin_x: Num,
}

#[derive(Default)]
pub(crate) struct Built {
    /// Which build this is, and zero for an empty level. No two are the same.
    made: u64,
    index: FixedCollision,
    solids: Vec<Fixed>,
    /// How many spans each piece in the recipe contributed to `solids`. Purely geometric,
    /// so geometry-keyed cache entries can be shared while authoritative piece IDs come
    /// from the world's `Recipe`.
    piece_span_counts: Vec<usize>,
    tile_bounds: BTreeMap<Layer, Rect>,
    boundary: tile_collision::Boundary,
    marks: BTreeMap<Mark, Vec<Vec2>>,
    bounds: Rect,
}

fn min(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x.min(b.x), a.y.min(b.y))
}
fn max(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x.max(b.x), a.y.max(b.y))
}

impl Built {
    fn compile(recipe: &Recipe, tiles: &Tileset, content: &Catalog) -> Result<Self> {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let mut out = Self {
            made: MADE.fetch_add(1, Ordering::Relaxed) + 1,
            ..Self::default()
        };
        let mut bounds = None;
        let mut cover = |rect: Rect| {
            bounds = Some(bounds.map_or(rect, |existing: Rect| {
                Rect::new(min(existing.min, rect.min), max(existing.max, rect.max))
            }));
        };
        for piece in &recipe.pieces {
            let first = out.solids.len();
            match piece.solid {
                SolidPiece::Rect(rect, layer) => {
                    let feel = piece.feel;
                    out.rectangle(rect, SolidLayer { layer, feel }, false, None);
                    cover(rect);
                }
                SolidPiece::Segment(from, to, layer) => {
                    out.solids.push(Fixed {
                        shape: Shape::Capsule {
                            start: planar(from),
                            end: planar(to),
                            radius: Num::ZERO.0,
                        },
                        layer,
                        feel: piece.feel,
                        one_way: false,
                        tiles: None,
                    });
                    cover(Rect::new(min(from, to), max(from, to)));
                }
                SolidPiece::Map(key, origin) => {
                    let map = &content.tiles[&key];
                    let (width, height) = map.size();
                    cover(Rect::new(origin, origin + vec2(width, height) * tiles.size));
                    out.map(map, origin, tiles);
                }
            }
            // Record only how many spans this piece contributed; the authoritative
            // piece identity comes from the world's Recipe, never the geometry cache.
            out.piece_span_counts.push(out.solids.len() - first);
        }
        out.bounds = bounds.unwrap_or_default();
        let invalid_collision = |error: thrum_sim2d::QueryError| {
            Error::refused(
                "T0609",
                "level collision",
                error.to_string(),
                "Use finite fixed shapes within the 2D query domain.",
            )
        };
        out.index = FixedCollision::new(out.solids.iter().map(|fixed| fixed.shape))
            .map_err(invalid_collision)?;
        out.boundary = tile_collision::Boundary::compile(&out).map_err(invalid_collision)?;
        Ok(out)
    }

    fn rectangle(
        &mut self,
        rect: Rect,
        SolidLayer { layer, feel }: SolidLayer,
        one_way: bool,
        tiles: Option<TileSpan>,
    ) {
        let fixed = Fixed {
            shape: Shape::Box {
                minimum: planar(if one_way {
                    vec2(rect.min.x, rect.max.y)
                } else {
                    rect.min
                }),
                maximum: planar(rect.max),
            },
            layer,
            feel,
            one_way,
            tiles,
        };
        if fixed.is_solid_tile() {
            self.tile_bounds
                .entry(layer)
                .and_modify(|bounds| {
                    *bounds = Rect::new(min(bounds.min, rect.min), max(bounds.max, rect.max));
                })
                .or_insert(rect);
        }
        self.solids.push(fixed);
    }

    fn map(&mut self, map: &Tilemap, origin: Vec2, tiles: &Tileset) {
        // Coalesce a contiguous horizontal face for the solver. Exact tile
        // overlap results can still map the span back to its original cells.
        let mut run: Option<(Cell, Cell, SolidLayer, bool)> = None;
        let finish =
            |out: &mut Self, (first, last, layer, one_way): (Cell, Cell, SolidLayer, bool)| {
                let top = map.size().1 - first.1;
                let lower = origin + vec2(first.0, top - 1) * tiles.size;
                let upper = origin + vec2(last.0 + 1, top) * tiles.size;
                out.rectangle(
                    Rect::new(lower, upper),
                    layer,
                    one_way,
                    Some(TileSpan {
                        first,
                        count: last.0 - first.0 + 1,
                        size: tiles.size,
                        origin_x: origin.x,
                    }),
                );
            };
        for (cell, glyph) in map.cells() {
            let meaning = tiles.glyphs.get(&glyph);
            if let Some(mark) = meaning.and_then(|glyph| glyph.mark) {
                self.marks
                    .entry(mark)
                    .or_default()
                    .push(origin + map.centre(cell) * tiles.size);
            }
            let solid = meaning.and_then(|glyph| glyph.solid);
            if let Some((_, last, layer, one_way)) = &mut run
                && last.1 == cell.1
                && last.0 + 1 == cell.0
                && solid == Some((*layer, *one_way))
            {
                *last = cell;
                continue;
            }
            if let Some(run) = run.take() {
                finish(self, run);
            }
            if let Some((layer, one_way)) = solid {
                run = Some((cell, cell, layer, one_way));
            }
        }
        if let Some(run) = run {
            finish(self, run);
        }
    }
}

type Hits = SmallVec<[Hit; 4]>;

/// Read-only queries of a scene's fixed collision.
///
/// ```
/// use thrum::prelude::*;
/// fn can_see(level: Level2d, end: Vec2) -> bool {
///     level.ray(Vec2::ZERO, end).first_hit().is_none()
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Level2d<'t> {
    built: &'t Built,
    piece_ids: &'t [u64],
    count: usize,
    requests: Option<&'t Mutex<Requests>>,
    dt: Num,
    looked: Option<&'t Looked>,
}

impl<'t> Level2d<'t> {
    /// Say that a rule looked at this many pieces one by one.
    pub(crate) fn look_at(&self, pieces: usize) {
        if let Some(looked) = self.looked {
            looked.at(pieces);
        }
    }

    /// Every solid piece on every layer, in the level's built order, with whether it is
    /// one-way: what the rigid-body step meets as static shapes. Each span's identity
    /// combines its authoritative `LevelPiece` ID from the world's recipe with its local
    /// span ordinal.
    pub(crate) fn fixed_shapes(&self) -> impl Iterator<Item = (u128, Shape, Feel, bool)> + 't {
        let ids = self
            .piece_ids
            .iter()
            .zip(&self.built.piece_span_counts)
            .flat_map(|(&piece_id, &spans)| {
                (0..spans).map(move |span| (u128::from(piece_id) << 63) | span as u128)
            });
        self.built
            .solids
            .iter()
            .zip(ids)
            .map(|(fixed, id)| (id, fixed.shape, fixed.feel, fixed.one_way))
    }

    /// What [`fixed_shapes`](Self::fixed_shapes) answers follows from these.
    pub(crate) fn fixed_from(&self) -> (u64, &'t [u64]) {
        (self.built.made, self.piece_ids)
    }

    pub(crate) const fn view(
        built: &'t Built,
        piece_ids: &'t [u64],
        count: usize,
        requests: Option<&'t Mutex<Requests>>,
        dt: Num,
    ) -> Self {
        Self {
            built,
            piece_ids,
            count,
            requests,
            dt,
            looked: None,
        }
    }

    /// Sweep a point against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn clear(tiles: Level2d, to: Vec2) -> bool { tiles.ray(Vec2::ZERO, to).first_hit().is_none() }
    /// ```
    pub fn ray(&self, from: Vec2, to: Vec2) -> Swept<'t> {
        self.sweep_circle(from, to, 0)
    }

    /// Sweep a circle against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(tiles: Level2d, to: Vec2) -> bool { tiles.sweep_circle(Vec2::ZERO, to, 0.25).first_hit().is_some() }
    /// ```
    pub fn sweep_circle(&self, from: Vec2, to: Vec2, radius: impl Into<Num>) -> Swept<'t> {
        Swept::fixed(
            *self,
            BodyPath::straight(from, to, Geometry::Circle(radius.into())),
        )
    }

    /// Advance a character's own collider against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn walk(tiles: Level2d, from: Vec2, body: &Collider2d, step: Vec2) -> Vec2 {
    ///     tiles.move_shape(from, body, step).on(Layer::new("floor")).position
    /// }
    /// ```
    pub fn move_shape(&self, from: Vec2, shape: &Collider2d, step: Vec2) -> Move2d<'t> {
        Move2d::fixed(*self, from, *shape, step)
    }

    /// Find fixed tiles touching the given shape.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hurt(tiles: Level2d, at: Vec2, body: &Collider2d) -> bool {
    ///     tiles.touching(at, body).on(Layer::new("spikes")).any()
    /// }
    /// ```
    pub fn touching(&self, at: Vec2, shape: &Collider2d) -> FoundTiles<'t> {
        FoundTiles {
            level: *self,
            body: *shape,
            at,
            layers: None,
        }
    }

    /// Find the first solid layer at a point in recipe order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn occupied(tiles: Level2d, at: Vec2) -> bool { tiles.solid_at(at).is_some() }
    /// ```
    pub fn solid_at(&self, point: Vec2) -> Option<Layer> {
        self.touching(point, &Collider2d::circle(0))
            .first()
            .map(|tile| tile.layer)
    }

    /// Locate the only occurrence of a mark. If it is missing or repeated, the tick is refused.
    ///
    /// # Panics
    /// A mark is missing or repeated when called outside a rule.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn start(tiles: Level2d) -> Vec2 { tiles.mark(Mark::new("start")) }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn mark(&self, mark: Mark) -> Vec2 {
        let marks = self.built.marks.get(&mark).map_or(&[][..], Vec::as_slice);
        if let &[one] = marks {
            return one;
        }
        let error = Error::refused(
            "T0608",
            format!("mark {mark:?}"),
            format!(
                "found {} occurrences where exactly one is required",
                marks.len()
            ),
            "Give this level exactly one such mark, or read Level2d::marks.",
        );
        assert!(self.requests.is_some(), "{error}");
        self.refuse(error);
        Vec2::ZERO
    }

    /// Visit occurrences of a mark in map and row order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn flags(tiles: Level2d) -> usize { tiles.marks(Mark::new("flag")).count() }
    /// ```
    pub fn marks(&self, mark: Mark) -> impl Iterator<Item = Vec2> + '_ {
        self.built.marks.get(&mark).into_iter().flatten().copied()
    }

    /// What is solid here, for a look at the whole level: the box round each shape, on its layer.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(crate) fn solids(&self) -> impl Iterator<Item = (Layer, Rect)> + 't {
        let point = |at: thrum_core::profile::Vector| vec2(Num(at.x), Num(at.y));
        self.built.solids.iter().map(move |fixed| {
            let (low, high) = match fixed.shape {
                Shape::Circle { centre, radius } => {
                    let reach = vec2(Num(radius), Num(radius));
                    (point(centre) - reach, point(centre) + reach)
                }
                Shape::Box { minimum, maximum } => (point(minimum), point(maximum)),
                Shape::Capsule { start, end, .. } => {
                    (min(point(start), point(end)), max(point(start), point(end)))
                }
            };
            (fixed.layer, Rect::new(low, high))
        })
    }

    /// Every mark, with the name it was made with.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(crate) fn every_mark(&self) -> impl Iterator<Item = (Mark, Vec2)> + 't {
        let marks = self.built.marks.iter();
        marks.flat_map(|(mark, places)| places.iter().map(|at| (*mark, *at)))
    }

    /// Bounds of the maps and fixed shapes in world space.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn far_edge(tiles: Level2d) -> Num { tiles.bounds().max.x }
    /// ```
    pub const fn bounds(&self) -> Rect {
        self.built.bounds
    }

    /// Number of current map and shape pieces in the recipe.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn empty(tiles: Level2d) -> bool { tiles.piece_count() == 0 }
    /// ```
    pub const fn piece_count(&self) -> usize {
        self.count
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn refuse(&self, error: Error) {
        if let Some(requests) = self.requests {
            requests
                .lock()
                .expect("level request")
                .error
                .get_or_insert(error.here());
        }
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn hits(&self, path: &BodyPath, filter: &Filter) -> Hits {
        if self.built.solids.is_empty() {
            return Hits::new();
        }
        let mut hits = SmallVec::<[(usize, Hit); 4]>::new();
        tile_collision::contacts(self.built, path, filter, |index, contact| match contact {
            Ok(hit) => hits.push((
                index,
                Hit::at(hit, None, self.built.solids[index].layer, self.dt),
            )),
            Err(error) => self.refuse(crate::space::spatial_error(error)),
        });
        hits.sort_unstable_by_key(|&(index, _)| index);
        hits.into_iter().map(|(_, hit)| hit).collect()
    }
}

/// A fixed shape touched by an overlap.
#[derive(Clone, Copy, Debug)]
///
/// ```
/// use thrum::prelude::*;
/// fn is_spike(tile: thrum::Tile) -> bool { tile.layer == Layer::new("spikes") }
/// ```
pub struct Tile {
    /// Cell of the map, if this shape came from a map.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn cell(tile: thrum::Tile) -> Option<thrum::Cell> { tile.cell }
    /// ```
    pub cell: Option<Cell>,
    /// The solid layer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn layer(tile: thrum::Tile) -> Layer { tile.layer }
    /// ```
    pub layer: Layer,
}

/// Fixed tiles covered by an overlap, optionally filtered by layer.
///
/// ```
/// use thrum::prelude::*;
/// fn count(found: thrum::FoundTiles) -> usize { found.iter().count() }
/// ```
pub struct FoundTiles<'t> {
    level: Level2d<'t>,
    body: Collider2d,
    at: Vec2,
    layers: Option<Layers>,
}

impl FoundTiles<'_> {
    /// Search the selected layers.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn danger(tiles: thrum::FoundTiles) -> bool { tiles.on(Layer::new("spikes")).any() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.layers = Some(layers.into());
        self
    }

    /// Whether the shape touches any matching fixed collision.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(found: thrum::FoundTiles) -> bool { found.any() }
    /// ```
    pub fn any(&self) -> bool {
        self.first().is_some()
    }

    /// First matching tile in recipe order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn first(found: thrum::FoundTiles) -> Option<thrum::Tile> { found.first() }
    /// ```
    pub fn first(&self) -> Option<Tile> {
        self.iter().next()
    }

    /// Visit matching tiles in recipe order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn count(found: thrum::FoundTiles) -> usize { found.iter().count() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Tile> + use<> {
        let mut result = SmallVec::<[(usize, Tile); 8]>::new();
        let at = self.body.centre_at(self.at);
        let path = BodyPath::straight(at, at, self.body.geometry());
        let (lower, upper) = path.bounds();
        let shape = self.body.shape(at);
        self.level
            .built
            .index
            .visit(planar(lower), planar(upper), |index| {
                let fixed = self.level.built.solids[index];
                if self
                    .layers
                    .as_ref()
                    .is_some_and(|layers| !layers.contains(fixed.layer))
                    || !shape.intersects_shape(fixed.shape)
                {
                    return;
                }
                let mut push = |cell| {
                    result.push((
                        index,
                        Tile {
                            cell,
                            layer: fixed.layer,
                        },
                    ));
                };
                if let Some(span) = fixed.tiles
                    && let Shape::Box { minimum, maximum } = fixed.shape
                {
                    let size = span.size.0;
                    let from = ((lower.x.0 - minimum.x) / size)
                        .floor()
                        .to_i32()
                        .saturating_sub(1);
                    let to = ((upper.x.0 - minimum.x) / size)
                        .ceil()
                        .to_i32()
                        .saturating_add(1);
                    let first = u32::try_from(from).unwrap_or(0);
                    let end = u32::try_from(to).unwrap_or(0).min(span.count);
                    for offset in first..end {
                        let mut cell_min = minimum;
                        let mut cell_max = maximum;
                        let column = span.first.0 + offset;
                        cell_min.x = span.origin_x.0 + Num::from(column).0 * size;
                        cell_max.x = span.origin_x.0 + Num::from(column + 1).0 * size;
                        if shape.intersects_shape(Shape::Box {
                            minimum: cell_min,
                            maximum: cell_max,
                        }) {
                            push(Some((span.first.0 + offset, span.first.1)));
                        }
                    }
                } else {
                    push(None);
                }
            });
        result.sort_unstable_by_key(|&(index, tile)| (index, tile.cell));
        result.into_iter().map(|(_, tile)| tile)
    }
}

impl IntoIterator for FoundTiles<'_> {
    type Item = Tile;
    type IntoIter = std::vec::IntoIter<Tile>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter().collect::<Vec<_>>().into_iter()
    }
}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// let _scratch = <Level2d as thrum::__derive::Param>::State::default();
/// ```
pub struct LevelLoan {
    built: Arc<Built>,
    piece_ids: Vec<u64>,
    count: usize,
    requests: Option<Arc<Mutex<Requests>>>,
    dt: Num,
    looked: Looked,
}

pub(crate) static EMPTY_LEVEL: std::sync::LazyLock<Arc<Built>> =
    std::sync::LazyLock::new(Arc::default);

impl Default for LevelLoan {
    fn default() -> Self {
        Self {
            built: Arc::clone(&EMPTY_LEVEL),
            piece_ids: Vec::new(),
            count: 0,
            requests: None,
            dt: Num::ZERO,
            looked: Looked::default(),
        }
    }
}

// SAFETY: Only the immutable compiled collision is lent for the rule.
#[expect(unsafe_code, reason = "trusted SDK fixed-collision adapter")]
unsafe impl Param for Level2d<'_> {
    type State = LevelLoan;
    type Item<'t> = Level2d<'t>;

    fn describe(_: &str, _: &mut ParameterList) {}
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state
            .built
            .clone_from(&context.candidate.state.level_built.0);
        state.piece_ids.clear();
        state
            .piece_ids
            .extend(context.candidate.state.level.pieces.iter().map(|p| p.id.0));
        state.count = context.candidate.state.level.pieces.len();
        state.requests = Some(Arc::clone(&context.candidate.requests));
        state.dt = context.tick.dt();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        Level2d {
            looked: Some(&state.looked),
            ..Level2d::view(
                &state.built,
                &state.piece_ids,
                state.count,
                state.requests.as_deref(),
                state.dt,
            )
        }
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        state.looked.tell(context);
        state.built = Arc::clone(&EMPTY_LEVEL);
        state.piece_ids.clear();
        state.count = 0;
        state.requests = None;
        state.dt = Num::ZERO;
        Ok(())
    }
}
impl ReadOnly for Level2d<'_> {}

#[doc(hidden)]
#[derive(Default)]
struct LevelEdits {
    recipe: Option<Recipe>,
    spawns: Vec<(LevelPiece, Placed, u64)>,
}

#[doc(hidden)]
#[derive(Default)]
///
/// ```
/// use thrum::prelude::*;
/// let _scratch = <LevelMut2d as thrum::__derive::Param>::State::default();
/// ```
pub struct LevelEditLoan {
    edits: LevelEdits,
    prior: Arc<Recipe>,
    tiles: Arc<Tileset>,
    content: Arc<Catalog>,
    limit: usize,
    tick: u64,
    requests: Arc<Mutex<Requests>>,
}

/// Edit a scene's level at the rule barrier.
///
/// ```
/// use thrum::prelude::*;
/// fn add_gate(mut level: LevelMut2d) {
///     level.add_rect(Rect::centered(vec2(5, 3), 1, 4), Layer::new("walls"));
/// }
/// ```
pub struct LevelMut2d<'t> {
    edits: &'t mut LevelEdits,
    prior: &'t Recipe,
    tiles: &'t Tileset,
    content: &'t Catalog,
    limit: usize,
    requests: &'t Mutex<Requests>,
}

impl LevelMut2d<'_> {
    fn recipe(&mut self) -> &mut Recipe {
        self.edits.recipe.get_or_insert_with(|| self.prior.clone())
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn refuse(&self, error: Error) {
        self.requests
            .lock()
            .expect("level edits")
            .error
            .get_or_insert(error.here());
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn add(&mut self, solid: SolidPiece, sheet: Option<Arc<str>>, feel: Feel) -> LevelPiece {
        if let Some(why) = feel.fault() {
            self.refuse(Error::refused("T0609", "level piece", why, Feel::FIX));
            return LevelPiece(0);
        }
        let limit = self.limit;
        let recipe = self.recipe();
        if recipe.pieces.len() >= limit {
            self.refuse(Error::refused(
                "T0607",
                "level recipe",
                format!("all {limit} piece slots are in use"),
                "Remove a piece or raise the scene's level_shapes limit.",
            ));
            return LevelPiece(0);
        }
        let Some(next) = recipe.next.checked_add(1) else {
            self.refuse(Error::invalid("level piece", "piece handles are exhausted"));
            return LevelPiece(0);
        };
        recipe.next = next;
        let id = LevelPiece(next);
        let made = Made::here();
        recipe.pieces.push(Piece {
            id,
            solid,
            sheet,
            made,
            feel,
        });
        id
    }

    /// Replace the recipe with a map at the origin, staging its glyph spawns.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn start(mut level: LevelMut2d, map: &Tilemap) { level.load(map); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn load(&mut self, map: &Tilemap) -> TileLoad<'_> {
        self.clear();
        self.stage_map(map, Vec2::ZERO)
    }

    /// Add a map beside the existing pieces.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn extend(mut level: LevelMut2d, map: &Tilemap) -> LevelPiece {
    ///     level.add_tiles(map, vec2(16, 0)).piece()
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn add_tiles(&mut self, map: &Tilemap, origin: Vec2) -> TileLoad<'_> {
        self.stage_map(map, origin)
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn stage_map(&mut self, map: &Tilemap, origin: Vec2) -> TileLoad<'_> {
        let mut piece = LevelPiece(0);
        if let Some(key) = map.key.filter(|key| self.content.tiles.contains_key(key)) {
            let mut placements = SmallVec::<[Placed; 8]>::new();
            for (cell, glyph) in map.cells() {
                if glyph == ' ' {
                    continue;
                }
                let Some(meaning) = self.tiles.glyphs.get(&glyph) else {
                    self.refuse(Error::refused(
                        "T0604",
                        "tile map",
                        format!("unknown glyph {glyph:?} at {cell:?}"),
                        "Declare it in the scene's Tileset.",
                    ));
                    break;
                };
                if meaning.spawn.is_some() {
                    placements.push(Placed {
                        at: origin + map.centre(cell) * self.tiles.size,
                        cell,
                        glyph,
                    });
                }
            }
            let sheet = Arc::from(self.tiles.sheet.as_str());
            piece = self.add(SolidPiece::Map(key, origin), Some(sheet), Feel::default());
            if piece.0 != 0 {
                let mut requests = self.requests.lock().expect("level edits");
                let order = requests.level_order;
                requests.level_order += 1;
                self.edits
                    .spawns
                    .extend(placements.into_iter().map(|placed| (piece, placed, order)));
            }
        } else {
            self.refuse(Error::refused(
                "T0606",
                "tile map",
                "this map has no identity in the game's content",
                "Keep the map in a Content record or register it with TestSetup::with_content.",
            ));
        }
        let recipe = self.recipe();
        TileLoad {
            piece,
            sheet: recipe
                .pieces
                .last_mut()
                .filter(|entry| entry.id == piece)
                .and_then(|entry| entry.sheet.as_mut()),
        }
    }

    /// Draw a map that stands with another sheet, whose tiles have the same names. Its walls and what
    /// it spawned stay, so dusk falls without a second set of coins. Gives whether the piece is a map
    /// that stands.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn nightfall(mut level: LevelMut2d, streets: LevelPiece) -> bool {
    ///     level.redraw(streets, "night")
    /// }
    /// ```
    pub fn redraw(&mut self, piece: LevelPiece, sheet: impl Into<Arc<str>>) -> bool {
        let mut pieces = self.recipe().pieces.iter_mut();
        let entry = pieces.find(|entry| entry.id == piece);
        let Some(drawn) = entry.and_then(|entry| entry.sheet.as_mut()) else {
            return false;
        };
        *drawn = sheet.into();
        true
    }

    /// Add a solid rectangle. The layer says how slippery and how bouncy it is, as
    /// `WALLS.bounce(0.8)`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn gate(mut level: LevelMut2d) -> LevelPiece {
    ///     level.add_rect(Rect::centered(vec2(2, 2), 1, 2), Layer::new("walls"))
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn add_rect(&mut self, rect: Rect, layer: impl Into<SolidLayer>) -> LevelPiece {
        let SolidLayer { layer, feel } = layer.into();
        self.add(SolidPiece::Rect(rect, layer), None, feel)
    }

    /// Add a solid segment.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ramp(mut level: LevelMut2d) -> LevelPiece {
    ///     level.add_segment(vec2(0, 0), vec2(4, 2), Layer::new("ramps"))
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn add_segment(
        &mut self,
        from: Vec2,
        to: Vec2,
        layer: impl Into<SolidLayer>,
    ) -> LevelPiece {
        let SolidLayer { layer, feel } = layer.into();
        self.add(SolidPiece::Segment(from, to, layer), None, feel)
    }

    /// Remove a live piece once. The recipe slot is immediately reusable.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn open(mut level: LevelMut2d, gate: LevelPiece) -> bool { level.remove(gate) }
    /// ```
    pub fn remove(&mut self, piece: LevelPiece) -> bool {
        let recipe = self.recipe();
        let Some(index) = recipe.pieces.iter().position(|entry| entry.id == piece) else {
            return false;
        };
        recipe.pieces.remove(index);
        self.edits.spawns.retain(|(entry, ..)| *entry != piece);
        true
    }

    /// Clear the maps, marks and fixed collision from the recipe.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn empty(mut level: LevelMut2d) { level.clear(); }
    /// ```
    pub fn clear(&mut self) {
        self.recipe().leave();
        self.edits.spawns.clear();
    }
}

/// A staged tile map and its optional drawing sheet override.
///
/// ```
/// use thrum::prelude::*;
/// fn handle(load: thrum::TileLoad) -> LevelPiece { load.piece() }
/// ```
pub struct TileLoad<'t> {
    piece: LevelPiece,
    sheet: Option<&'t mut Arc<str>>,
}

impl TileLoad<'_> {
    /// Change the map's drawing sheet by its stable asset name.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn build(mut level: LevelMut2d, map: &Tilemap) { level.load(map).drawn_with("snow"); }
    /// ```
    pub fn drawn_with(self, sheet: impl Into<Arc<str>>) -> LevelPiece {
        if let Some(current) = self.sheet {
            *current = sheet.into();
        }
        self.piece
    }

    /// The recipe piece this map added.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn handle(load: thrum::TileLoad) -> LevelPiece { load.piece() }
    /// ```
    pub const fn piece(&self) -> LevelPiece {
        self.piece
    }
}

// SAFETY: Each invocation lends only its own exclusive edit batch.
#[expect(unsafe_code, reason = "trusted SDK level edit adapter")]
unsafe impl Param for LevelMut2d<'_> {
    type State = LevelEditLoan;
    type Item<'t> = LevelMut2d<'t>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<LevelEdits>(name);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        let candidate = context.candidate;
        state.edits.recipe = None;
        state.edits.spawns.clear();
        state.prior.clone_from(&candidate.state.level);
        state.tiles.clone_from(&candidate.tiles);
        state.content.clone_from(&candidate.content);
        state.limit = candidate.level_limit;
        state.tick = context.tick.number().0;
        state.requests.clone_from(&candidate.requests);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        LevelMut2d {
            edits: &mut state.edits,
            prior: &state.prior,
            tiles: &state.tiles,
            content: &state.content,
            limit: state.limit,
            requests: &state.requests,
        }
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        if let Some(recipe) = state.edits.recipe.take()
            && recipe != *context.candidate.state.level
        {
            let candidate = &mut *context.candidate;
            let built = candidate.level_cache.build(
                candidate.state.scene,
                &recipe,
                &candidate.tiles,
                &candidate.content,
            )?;
            if !Arc::ptr_eq(&built, &candidate.state.level_built.0) {
                if candidate.state.level.used() {
                    candidate
                        .level_cache
                        .retain_tick(state.tick, &candidate.state.level_built.0);
                }
                candidate.level_cache.retain_tick(state.tick, &built);
                candidate.state.level_built.0 = built;
            }
            candidate.state.level = Arc::new(recipe);
        }
        context.candidate.glyphs.extend(
            state
                .edits
                .spawns
                .drain(..)
                .map(|(_, placed, order)| (placed, order)),
        );
        Ok(())
    }
}

pub(crate) fn edits(signature: &crate::rule::access::Signature) -> bool {
    use crate::rule::access::Parameter;
    use std::any::TypeId;
    signature.0.iter().any(|parameter| {
        matches!(parameter,
        Parameter::Exclusive(_, access) if access.id == TypeId::of::<LevelEdits>())
    })
}
