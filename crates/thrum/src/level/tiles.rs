use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex},
};

use crate::{
    Data, Error, Num, Prefab, Result, SolidLayer, Spawn, Vec2,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    made::Made,
    rule::{
        Invocation, ReadFunction, RuleNames, RuleOrigin,
        params::{Param, ParameterList, ReadContext, ReadOnly},
    },
    vec2,
};
#[cfg(feature = "multiplayer")]
use crate::{Layer, solid_layer::Feel};

/// The column and row of a cell, zero-based from the top left.
///
/// ```
/// use thrum::prelude::*;
/// let _: thrum::Cell = (2, 3);
/// ```
pub type Cell = (u32, u32);

/// A named place at the centre of one or more level cells.
///
/// ```
/// use thrum::Mark;
/// const START: Mark = Mark::new("start");
/// assert_ne!(START, Mark::new("finish"));
/// ```
#[derive(Clone, Copy)]
pub struct Mark {
    id: u128,
    label: Option<&'static str>,
}

impl Mark {
    /// Name a place used by a tileset.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _start = Mark::new("start");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self {
            label: Some(name),
            ..Self::from_name(name)
        }
    }

    pub(crate) const fn from_name(name: &str) -> Self {
        Self {
            id: schema_id(name, &[]),
            label: None,
        }
    }
}

impl fmt::Debug for Mark {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        // One of a level file is told by the name that the file has.
        if let Some(label) = self.label.or_else(|| crate::data::names::of(self.id)) {
            write!(out, "{label:?}")
        } else {
            write!(out, "{:032x}", self.id)
        }
    }
}

impl PartialEq for Mark {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Mark {}

impl PartialOrd for Mark {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Mark {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}

impl Data for Mark {
    const SCHEMA: &'static str = "thrum::Mark";
    const MAX_ENCODED_BYTES: usize = 16;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.id.write(writer);
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        self.id.dev_read()
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> Result<Self> {
        let id = u128::dev_decode(value)?;
        Ok(Self { id, label: None })
    }

    fn read(reader: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        Ok(Self {
            id: u128::read(reader)?,
            label: None,
        })
    }
}

/// Rows of glyphs stored in a content record.
///
/// ```
/// use thrum::Tilemap;
/// let map = Tilemap::from_rows([" #", "##"]);
/// assert_eq!(map.cells_with('#').count(), 3);
/// ```
#[derive(Clone, Debug)]
pub struct Tilemap {
    pub(super) key: Option<u128>,
    rows: Arc<[String]>,
    size: Cell,
}

impl Tilemap {
    /// Make a tile map from rows in an authored record or a test fixture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _map = Tilemap::from_rows(["# ", "##"]);
    /// ```
    ///
    /// # Panics
    /// A map exceeds the 32-bit count of columns or rows.
    pub fn from_rows(rows: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let rows: Arc<[String]> = rows.into_iter().map(Into::into).collect();
        let width = rows
            .iter()
            .map(|row| row.chars().count())
            .max()
            .unwrap_or(0);
        let size = (
            u32::try_from(width).expect("tile width"),
            u32::try_from(rows.len()).expect("tile height"),
        );
        Self {
            key: None,
            rows,
            size,
        }
    }

    /// Width and height in cells, using the widest row.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Tilemap::from_rows(["##", "#"]).size(), (2, 2));
    /// ```
    pub const fn size(&self) -> Cell {
        self.size
    }

    /// The authored rows from top to bottom.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let map = Tilemap::from_rows(["top", "bottom"]);
    /// assert_eq!(map.rows().next(), Some("top"));
    /// ```
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &str> {
        self.rows.iter().map(String::as_str)
    }

    /// The glyph at a cell. Missing cells count as space.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Tilemap::from_rows(["# "]).glyph_at((0, 0)), '#');
    /// ```
    pub fn glyph_at(&self, (column, row): Cell) -> char {
        self.rows
            .get(row as usize)
            .and_then(|row| row.chars().nth(column as usize))
            .unwrap_or(' ')
    }

    /// Visit authored cells in row order, from left to right.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let map = Tilemap::from_rows(["##"]);
    /// assert_eq!(map.cells().count(), 2);
    /// ```
    pub fn cells(&self) -> impl Iterator<Item = (Cell, char)> + '_ {
        (0..self.size.1).zip(self.rows()).flat_map(|(y, row)| {
            (0..self.size.0)
                .zip(row.chars())
                .map(move |(x, glyph)| ((x, y), glyph))
        })
    }

    /// Visit the cell centres of a glyph with unit tiles and the origin at the bottom left.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let map = Tilemap::from_rows([" #"]);
    /// assert_eq!(map.cells_with('#').next(), Some(vec2(1.5, 0.5)));
    /// ```
    pub fn cells_with(&self, glyph: char) -> impl Iterator<Item = Vec2> + '_ {
        self.cells()
            .filter(move |&(_, found)| found == glyph)
            .map(|(cell, _)| self.centre(cell))
    }

    pub(super) fn centre(&self, (column, row): Cell) -> Vec2 {
        vec2(Num::from(column) + 0.5, Num::from(self.size.1 - row) - 0.5)
    }

    pub(crate) fn bind(&mut self, key: u128) {
        self.key = Some(key);
    }
}

/// Where a glyph's spawn function was placed.
///
/// ```
/// use thrum::prelude::*;
/// fn coin(placed: Placed) -> impl Spawn { (Transform2d::at(placed.at.x, placed.at.y),) }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// The world position at the cell centre.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn x(placed: Placed) -> Num { placed.at.x }
    /// ```
    pub at: Vec2,
    /// The zero-based column and row.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn row(placed: Placed) -> u32 { placed.cell.1 }
    /// ```
    pub cell: Cell,
    /// The character in the level file.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn token(placed: Placed) -> char { placed.glyph }
    /// ```
    pub glyph: char,
}

// SAFETY: The glyph callback lends a copy of its placement.
#[expect(unsafe_code, reason = "trusted SDK glyph adapter")]
unsafe impl Param for Placed {
    type State = Option<Self>;
    type Item<'t> = Self;

    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(crate::rule::access::Parameter::GlyphIdentity(
            name.to_owned(),
        ));
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Some(context.candidate.placed.ok_or_else(|| {
            Error::refused(
                "T0610",
                context.name,
                "Placed is only available to a glyph spawn",
                "Use this function in Tileset::spawns.",
            )
        })?);
        Ok(())
    }

    fn item(state: &mut Self::State, _: &ReadContext<'_>) -> Self {
        state.expect("prepared glyph placement")
    }
}

impl ReadOnly for Placed {}

#[derive(Default)]
pub(super) struct Glyph {
    pub(super) solid: Option<(SolidLayer, bool)>,
    pub(super) mark: Option<Mark>,
    pub(super) spawn: Option<GlyphSpawn>,
    tile: Option<String>,
}

#[cfg(feature = "multiplayer")]
#[derive(Data)]
pub(crate) struct MatchGlyph {
    code: u32,
    solid: Option<(Layer, bool, Feel)>,
    mark: Option<Mark>,
    spawn_prefab: Option<u128>,
}

/// The scene's meaning for each glyph, with its default drawing sheet.
///
/// ```
/// use thrum::prelude::*;
/// let set = Tileset::new("stone").solid('#', Layer::new("terrain")).marks('@', Mark::new("start"));
/// Scene::<()>::default().tiles(set);
/// ```
pub struct Tileset {
    pub(super) sheet: String,
    pub(super) size: Num,
    pub(super) glyphs: BTreeMap<char, Glyph>,
}

impl Default for Tileset {
    fn default() -> Self {
        Self {
            sheet: String::new(),
            size: Num::ONE,
            glyphs: BTreeMap::new(),
        }
    }
}

impl Tileset {
    pub(crate) fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }

    // The ordered glyph recipe includes what rules can encounter, not the
    // chosen sheet or picture used to draw it.
    #[cfg(feature = "multiplayer")]
    pub(crate) fn match_glyphs(
        &self,
    ) -> impl ExactSizeIterator<Item = (MatchGlyph, Option<&'static str>)> + '_ {
        self.glyphs.iter().map(|(&code, glyph)| {
            let spawn = glyph
                .spawn
                .as_ref()
                .map(|spawn| spawn.invoke.lock().expect("glyph callback").name);
            (
                MatchGlyph {
                    code: u32::from(code),
                    solid: glyph
                        .solid
                        .map(|(solid, one_way)| (solid.layer, one_way, solid.feel)),
                    mark: glyph.mark,
                    spawn_prefab: glyph.spawn.as_ref().and_then(|spawn| spawn.prefab),
                },
                spawn,
            )
        })
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) const fn match_tile_size(&self) -> Num {
        self.size
    }

    #[cfg(any(
        all(test, feature = "multiplayer"),
        all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )
    ))]
    pub(crate) fn drawn(&self, glyph: char) -> Option<&str> {
        self.glyphs.get(&glyph)?.tile.as_deref()
    }

    /// Select the default drawing sheet by its stable asset name.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone");
    /// ```
    pub fn new(sheet: impl Into<String>) -> Self {
        Self {
            sheet: sheet.into(),
            ..Self::default()
        }
    }

    /// Set the side length of a tile in world units.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone").tile_size(2);
    /// ```
    pub fn tile_size(mut self, size: impl Into<Num>) -> Self {
        self.size = size.into();
        self
    }

    /// Put a solid tile on the given layer, which says how slippery and how bouncy it is, as
    /// `WALLS.friction(0.02)`.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone").solid('#', Layer::new("walls"));
    /// ```
    pub fn solid(mut self, glyph: char, layer: impl Into<SolidLayer>) -> Self {
        self.glyphs.entry(glyph).or_default().solid = Some((layer.into(), false));
        self
    }

    /// Put a platform on the given layer that only blocks from above.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone").one_way('=', Layer::new("platforms"));
    /// ```
    pub fn one_way(mut self, glyph: char, layer: impl Into<SolidLayer>) -> Self {
        self.glyphs.entry(glyph).or_default().solid = Some((layer.into(), true));
        self
    }

    /// Name the centre of each occurrence of this glyph.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone").marks('@', Mark::new("start"));
    /// ```
    pub fn marks(mut self, glyph: char, mark: Mark) -> Self {
        self.glyphs.entry(glyph).or_default().mark = Some(mark);
        self
    }

    /// Draw the named tile at each occurrence of this glyph.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _set = Tileset::new("stone").draws(':', "vine");
    /// ```
    pub fn draws(mut self, glyph: char, tile: impl Into<String>) -> Self {
        self.glyphs.entry(glyph).or_default().tile = Some(tile.into());
        self
    }

    /// Spawn a prefab or call a read-only spawn function at each occurrence.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn coin(placed: Placed) -> impl Spawn { (Transform2d::at(placed.at.x, placed.at.y),) }
    /// let _set = Tileset::new("stone").spawns('o', coin);
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn spawns<M>(mut self, glyph: char, spawn: impl TileSpawn<M>) -> Self {
        self.glyphs.entry(glyph).or_default().spawn = Some(GlyphSpawn {
            made: Made::here(),
            ..spawn.prepare()
        });
        self
    }

    pub(crate) fn names(&self, glyph: char) -> bool {
        self.glyphs.contains_key(&glyph)
    }

    pub(crate) fn validate(&self) -> Result {
        if self.size <= 0 || !thrum_core::profile::StateEncode::is_finite(&self.size.0) {
            return Err(Error::invalid(
                "tile size",
                "use a finite positive tile size",
            ));
        }
        if self.glyphs.contains_key(&' ') {
            return Err(Error::invalid("tileset", "a space must stay empty"));
        }
        Ok(())
    }

    pub(crate) fn callbacks(&self) -> impl Iterator<Item = &GlyphSpawn> {
        self.glyphs
            .values()
            .filter_map(|glyph| glyph.spawn.as_ref())
    }

    pub(crate) fn callback(&self, glyph: char) -> &GlyphSpawn {
        self.glyphs[&glyph]
            .spawn
            .as_ref()
            .expect("glyph spawn was staged")
    }
}

#[doc(hidden)]
///
/// ```
/// use thrum::__derive::{GlyphSpawn, TileSpawn};
/// let _: GlyphSpawn = (|| ()).prepare();
/// ```
pub trait TileSpawn<M> {
    ///
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::__derive::{GlyphSpawn, TileSpawn};
    /// let _: GlyphSpawn = (|| ()).prepare();
    /// ```
    fn prepare(self) -> GlyphSpawn;
}

impl<F, M, O: Spawn> TileSpawn<(M, O)> for F
where
    F: ReadFunction<M, O>,
{
    fn prepare(self) -> GlyphSpawn {
        GlyphSpawn::new(self.compile(), None)
    }
}

impl TileSpawn<()> for Prefab {
    fn prepare(self) -> GlyphSpawn {
        use crate::__derive::RuleFunction;
        GlyphSpawn::new(
            (move |placed: Placed| self.at_point(placed.at)).compile(),
            Some(self.kept_key()),
        )
    }
}

#[doc(hidden)]
///
/// ```
/// use thrum::__derive::{GlyphSpawn, TileSpawn};
/// let _: GlyphSpawn = (|| ()).prepare();
/// ```
pub struct GlyphSpawn {
    pub(crate) invoke: Mutex<Invocation<()>>,
    prefab: Option<u128>,
    /// Where the tile set was given it.
    #[cfg_attr(
        not(feature = "dev"),
        expect(dead_code, reason = "a dev build names it")
    )]
    pub(crate) made: Made,
}

impl GlyphSpawn {
    fn new<O: Spawn>(source: Invocation<O>, prefab: Option<u128>) -> Self {
        let Invocation {
            name,
            signature,
            stream,
            identity,
            mut invoke,
        } = source;
        let invoke = Invocation {
            name,
            signature,
            stream,
            identity,
            invoke: Box::new(move |context, parts| {
                let spawn = invoke(context, parts)?;
                context.changes.spawn(spawn);
                Ok(())
            }),
        };
        Self {
            invoke: Mutex::new(invoke),
            prefab,
            made: Made::default(),
        }
    }

    pub(crate) fn register(
        &self,
        names: &mut RuleNames,
        origin: RuleOrigin,
        module: Option<crate::RulesModule>,
    ) -> Result {
        let function = self.invoke.lock().expect("glyph callback");
        function
            .signature
            .validate_route(function.name, "glyph spawn")?;
        if let Some(module) = module
            && self.prefab.is_none()
        {
            function.check_module(module, "Tileset::spawns")?;
        }
        names.register(&function, origin)
    }
}
