use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex},
};

use smallvec::SmallVec;
use thrum_core::profile::Number;
use thrum_sim3d::{
    FixedLevel, Piece as Fixed, PieceBuilder, QueryError, Shape, SourceError, Vector3,
};

use crate::{
    Collider3d, Data, Error, Layer, Layers, LevelPiece, Light3d, Mark, Model, Move3d, Num, Result,
    SolidLayer, Swept3d, Transform3d, Vec3,
    data::DataWriter,
    made::Made,
    rule::params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    runtime::Requests,
    solid_layer::Feel,
    space::Filter,
    space3d::{Contact, finite, point, skin},
    vec3,
};

mod file;
mod flooded;
mod grass;
mod image;
mod plants;
mod shapes;
mod shown;
mod soil;
mod survey;
mod terrain;
mod water;

use file::FromFile;
pub(crate) use file::{Known, Plan, Standing, bring_in, stands};
pub use file::{LevelAsset, LevelCamera, LevelFile};
pub(crate) use flooded::Flooded;
#[cfg(feature = "play")]
pub(crate) use grass::Grown;
pub use plants::Plants;
pub(crate) use plants::Wood;
pub(crate) use shapes::Placed;
pub(crate) use soil::MadeOf;
pub use soil::{MapAsset, Noise, Soil, SoilAsset};
pub use terrain::Terrain;
pub use water::{GroundPoint, Water, WaterAt};

// The byte that says what a piece is, in a world's digest and in its image.
const TERRAIN: u8 = 0;
const MODEL: u8 = 1;
const BOX: u8 = 2;
/// A terrain with a material.
const MADE_TERRAIN: u8 = 3;
/// A terrain with soils.
const SOIL_TERRAIN: u8 = 4;
const WATER: u8 = 5;
/// What a piece is to a body, written before the piece where it is not what every piece is.
const FEEL: u8 = 6;
const PLANTS: u8 = 7;
/// A piece that a level file brought. A digest writes the file's number for it, and an image the
/// piece after that.
const FROM_FILE: u8 = 8;
const LAMP: u8 = 9;
/// What the world took from a level file.
const FILE: u8 = 10;

#[derive(Clone, Debug, PartialEq)]
enum Solid {
    Terrain(Terrain, Layer),
    /// A model, drawn where it stands and solid if it is on a layer.
    Model(Model, Transform3d, Option<Layer>),
    /// A box that is not drawn, by its centre and full size.
    Box(Vec3, Vec3, Layer),
    /// A lake or a river, which cuts the terrain.
    Water(Water),
    /// Plants that stand on the terrain.
    Plants(Plants),
    /// A lamp that nobody owns.
    Lamp(Light3d, Transform3d),
    /// Which objects of a level file the world holds, and the marks among them.
    File(Arc<Known>),
}

impl Solid {
    fn layer(&self) -> Option<Layer> {
        match self {
            Self::Terrain(_, layer) | Self::Box(_, _, layer) => Some(*layer),
            Self::Model(_, _, layer) => *layer,
            Self::Plants(plants) => plants.layer(),
            Self::Water(_) | Self::Lamp(..) | Self::File(_) => None,
        }
    }

    /// Whether two pieces are the same collision, whatever they look like.
    fn same_shape(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Model(a, at, _), Self::Model(b, there, _)) => {
                a.solid == b.solid && a.size.same_encoding(&b.size) && at.same_encoding(there)
            }
            (Self::Terrain(a, _), Self::Terrain(b, _)) => a.same_shape(b),
            (Self::Box(at, size, _), Self::Box(there, other, _)) => {
                at.same_encoding(there) && size.same_encoding(other)
            }
            _ => false,
        }
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        match self {
            Self::Terrain(terrain, layer) => {
                // A plain terrain is written as it was before a terrain had a material, and one of a
                // material as before it had soils, so the worlds and saves that hold one keep their
                // digests.
                let material = terrain.whole();
                let kind = match material {
                    Some(material) if material == Terrain::plain() => TERRAIN,
                    Some(_) => MADE_TERRAIN,
                    None => SOIL_TERRAIN,
                };
                kind.write(writer);
                terrain.id().write(writer);
                match (kind, material) {
                    (MADE_TERRAIN, Some(material)) => material.write(writer),
                    (SOIL_TERRAIN, _) => terrain.soils_name().write(writer),
                    _ => {}
                }
                layer.write(writer);
            }
            Self::Model(model, pose, layer) => {
                MODEL.write(writer);
                model.write(writer);
                pose.write(writer);
                layer.write(writer);
            }
            Self::Box(centre, size, layer) => {
                BOX.write(writer);
                centre.write(writer);
                size.write(writer);
                layer.write(writer);
            }
            Self::Water(water) => {
                WATER.write(writer);
                water.write(writer);
            }
            Self::Plants(plants) => {
                PLANTS.write(writer);
                plants.write(writer);
            }
            Self::Lamp(light, pose) => {
                LAMP.write(writer);
                light.write(writer);
                pose.write(writer);
            }
            Self::File(known) => {
                FILE.write(writer);
                known.level.write(writer);
                known.print.write(writer);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    id: LevelPiece,
    solid: Solid,
    made: Made,
    feel: Feel,
    /// The object of a level file that it is, if a file brought it.
    from: Option<FromFile>,
}

impl Piece {
    /// Whether a rule put it here, and not a level file.
    const fn coded(&self) -> bool {
        self.from.is_none() && !matches!(self.solid, Solid::File(_))
    }

    /// Write it for a digest. What a file brought has one number, so that a street of houses costs
    /// a tick next to nothing.
    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let Some(from) = self.from else {
            return self.write_whole(writer);
        };
        self.id.write(writer);
        FROM_FILE.write(writer);
        from.object.write(writer);
        from.print.write(writer);
    }

    fn write_whole(&self, writer: &mut DataWriter<'_, '_>) {
        self.id.write(writer);
        if !self.feel.is_plain() {
            FEEL.write(writer);
            self.feel.write(writer);
        }
        self.solid.write(writer);
    }
}

/// What a scene's 3D level is made of, in the order it was added. It is part of the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Recipe {
    next: u64,
    pieces: Vec<Piece>,
    marks: Vec<(Mark, Vec3)>,
}

/// One thing a level shows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Drawn<'t> {
    /// The ground as it stands, cut by its water.
    Terrain(&'t Terrain),
    Model(&'t Model, Transform3d),
}

impl Recipe {
    /// The terrain a rule loaded.
    fn loaded(&self) -> Option<&Terrain> {
        self.pieces.iter().find_map(|piece| match &piece.solid {
            Solid::Terrain(terrain, _) => Some(terrain),
            _ => None,
        })
    }

    /// What the world took from each level file.
    fn files(&self) -> impl Iterator<Item = &Known> {
        self.pieces.iter().filter_map(|piece| match &piece.solid {
            Solid::File(known) => Some(&**known),
            _ => None,
        })
    }

    /// Every mark, with where it is and how it is turned.
    fn every_mark(&self) -> impl Iterator<Item = (Mark, Transform3d)> {
        let own = self.marks.iter().map(|&(mark, at)| (mark, at.into()));
        own.chain(self.files().flat_map(|known| known.marks.iter().copied()))
    }

    /// The lamps that level files brought.
    pub(crate) fn lamps(&self) -> impl Iterator<Item = (&Light3d, &Transform3d)> {
        self.pieces.iter().filter_map(|piece| match &piece.solid {
            Solid::Lamp(light, pose) => Some((light, pose)),
            _ => None,
        })
    }

    fn waters(&self) -> impl Iterator<Item = &Water> + Clone {
        self.pieces.iter().filter_map(|piece| match &piece.solid {
            Solid::Water(water) => Some(water),
            _ => None,
        })
    }

    /// This level with the change that new code makes: `before` and `after` are what the old and
    /// the new code make on entering the scene. A piece that play took out stays out, one that play
    /// put in stays in, and a piece that changed keeps its name. None when nothing changes, or when
    /// a rule has since put another level in its place.
    #[cfg(feature = "dev")]
    pub(crate) fn brought_up(&self, before: &Self, after: &Self) -> Option<Self> {
        let same = |a: &Piece, b: &Piece| {
            a.solid == b.solid && a.feel == b.feel && a.from.is_none() && b.from.is_none()
        };
        // A level file holds the world to itself, by the names of its objects.
        let coded = |recipe: &Self| -> Vec<Piece> {
            recipe
                .pieces
                .iter()
                .filter(|piece| piece.coded())
                .cloned()
                .collect()
        };
        let (old, new) = (&coded(before), &coded(after));
        let shorter = old.len().min(new.len());
        let head = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
        let tail = old.iter().rev().zip(new.iter().rev());
        let tail = tail
            .take_while(|(a, b)| same(a, b))
            .count()
            .min(shorter - head);
        if head + tail == old.len().max(new.len()) && before.marks == after.marks {
            return None;
        }
        // Between what is the same at both ends, each piece became the one at its place.
        let middle = head..shorter - tail;
        let became = |index: usize| {
            if index < head || middle.contains(&index) {
                new.get(index)
            } else if index >= old.len() - tail {
                new.get(index + new.len() - old.len())
            } else {
                None
            }
        };
        let mut pieces: Vec<Option<Piece>> = self.pieces.iter().cloned().map(Some).collect();
        // An earlier save may have put new pieces after ones that the code makes later, so the search
        // goes on from the last find and then round from the start.
        let mut matched = vec![false; pieces.len()];
        let mut next = 0;
        for (index, piece) in old.iter().enumerate() {
            let standing = |at: &usize| !matched[*at] && same(&self.pieces[*at], piece);
            let Some(at) = (next..pieces.len()).chain(0..next).find(standing) else {
                continue;
            };
            matched[at] = true;
            next = at + 1;
            pieces[at] = became(index).map(|became| Piece {
                id: self.pieces[at].id,
                solid: became.solid.clone(),
                made: became.made,
                feel: became.feel,
                from: None,
            });
        }
        let another = !old.is_empty() && !matched.is_empty() && !matched.contains(&true);
        if another {
            return None;
        }
        let mut level = Self {
            next: self.next,
            pieces: pieces.into_iter().flatten().collect(),
            marks: self.marks.clone(),
        };
        for piece in new
            .get(shorter - tail..new.len() - tail)
            .unwrap_or_default()
        {
            level.next += 1;
            level.pieces.push(Piece {
                id: LevelPiece(level.next),
                solid: piece.solid.clone(),
                made: piece.made,
                feel: piece.feel,
                from: None,
            });
        }
        if self.marks == before.marks {
            level.marks.clone_from(&after.marks);
        }
        Some(level)
    }

    /// The line that loaded the terrain that lies in place of the scene's ground.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn terrain(&self) -> Option<Made> {
        let mut pieces = self.pieces.iter().rev();
        pieces.find_map(|piece| matches!(piece.solid, Solid::Terrain(..)).then_some(piece.made))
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

    /// The line that added a piece, and what the piece is.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn piece(&self, id: u64) -> Option<(Made, Option<Drawn<'_>>)> {
        let piece = self.pieces.iter().find(|piece| piece.id.0 == id)?;
        let drawn = match &piece.solid {
            Solid::Terrain(terrain, _) => Some(Drawn::Terrain(terrain)),
            Solid::Model(model, pose, _) => Some(Drawn::Model(model, *pose)),
            Solid::Box(..)
            | Solid::Water(_)
            | Solid::Plants(_)
            | Solid::Lamp(..)
            | Solid::File(_) => None,
        };
        Some((piece.made, drawn))
    }

    /// What each plant of a planting looks like.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn planted(&self, id: u64) -> Option<&Model> {
        let piece = self.pieces.iter().find(|piece| piece.id.0 == id)?;
        match &piece.solid {
            Solid::Plants(plants) => Some(&plants.model),
            _ => None,
        }
    }

    /// The lake or the river at a place of its surface, and the line that poured it.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn water_at(&self, place: [f64; 2]) -> Option<(LevelPiece, &'static str, Made)> {
        let waters = self.pieces.iter().filter_map(|piece| match &piece.solid {
            Solid::Water(water) => Some((water.away(place), piece, water.called())),
            _ => None,
        });
        waters
            .min_by(|(a, ..), (b, ..)| a.total_cmp(b))
            .map(|(_, piece, called)| (piece.id, called, piece.made))
    }

    #[cfg(feature = "dev")]
    pub(crate) const fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn same_recipe(&self, other: &Self) -> bool {
        let bytes = |recipe: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            recipe.encode(&mut DataWriter::new(&mut digest));
            digest.finish()
        };
        self.pieces.len() == other.pieces.len() && bytes(self) == bytes(other)
    }

    pub(crate) fn encode(&self, writer: &mut DataWriter<'_, '_>) {
        self.next.write(writer);
        (self.pieces.len() as u64).write(writer);
        for piece in &self.pieces {
            piece.write(writer);
        }
        self.write_marks(writer);
    }

    fn write_marks(&self, writer: &mut DataWriter<'_, '_>) {
        (self.marks.len() as u64).write(writer);
        for (mark, at) in &self.marks {
            mark.write(writer);
            at.write(writer);
        }
    }

    pub(crate) fn identity_count(&self) -> u64 {
        self.next
    }

    pub(crate) fn restore_identity_count(&mut self, next: u64) {
        self.next = next;
    }

    /// Whether the world holds a level, or has held one and so must not give its names again.
    pub(crate) fn used(&self) -> bool {
        self.next != 0 || !self.marks.is_empty()
    }

    pub(crate) fn leave(&mut self) {
        self.pieces.clear();
        self.marks.clear();
    }
}

/// The scene's own ground.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Floor {
    /// Hills, or none where it is level to the horizon with its top at height zero.
    land: Option<Terrain>,
    /// The layer it is solid on.
    layer: Option<SolidLayer>,
}

impl Floor {
    /// The ground a scene declares, if a level can stand on it.
    pub(crate) fn of(ground: Option<&crate::Ground>) -> Result<Self> {
        let land = ground.and_then(crate::Ground::land).cloned();
        if let Some(land) = &land {
            land.check()?;
        }
        let layer = ground.and_then(|ground| ground.layer);
        if let Some(why) = layer.and_then(|layer| layer.feel.fault()) {
            return Err(refused_with("the scene's ground", why, Feel::FIX));
        }
        Ok(Self { land, layer })
    }

    /// Its collision, and what that is made from.
    fn solid(&self) -> Option<Solid> {
        let layer = self.layer?.layer;
        Some(match &self.land {
            Some(land) => Solid::Terrain(land.clone(), layer),
            None => Solid::Box(vec3(0, -FLOOR_DEPTH, 0), vec3(0, 0, 0), layer),
        })
    }
}

impl crate::Ground {
    /// How high the ground lies above or below a place, whether or not it is solid.
    pub(crate) fn height_at(&self, at: Vec3) -> Option<Num> {
        match self.land() {
            Some(land) => land.surface(at),
            None => Some(Num::ZERO),
        }
    }
}

/// What built a piece of collision, so that a changed level builds only what changed.
struct Source {
    solid: Solid,
    feel: Feel,
    bit: u8,
    fixed: Fixed,
    /// The recipe entry, or none for the scene's own ground.
    entry: Option<usize>,
    /// The inside of a model, whose triangles say only where its surface is.
    inside: Option<Placed>,
    /// Where a planting's trunks stand.
    wood: Option<Arc<Wood>>,
}

impl Source {
    /// Whether a point is in the box around it. Under a terrain is solid, however deep.
    fn may_hold(&self, at: Vector3) -> bool {
        let (min, max) = self.fixed.world_bounds();
        let within = |low: Number, at: Number, high: Number| low <= at && at <= high;
        within(min.x, at.x, max.x)
            && within(min.z, at.z, max.z)
            && (matches!(self.solid, Solid::Terrain(..)) || within(min.y, at.y, max.y))
    }
}

/// The collision of a level, built from its recipe.
#[derive(Default)]
pub(crate) struct Built {
    floor: Floor,
    index: FixedLevel,
    sources: Vec<Source>,
    layers: Vec<Layer>,
    bounds: Bounds3d,
    /// The terrain as its water cut it, for a level that has any.
    flooded: Option<Arc<Flooded>>,
    /// Where the plants of each planting stand, by its place in the recipe.
    woods: Vec<(usize, Arc<Wood>)>,
}

impl Built {
    /// The terrain a level stands on, as its water cut it, if it has one.
    fn ground<'t>(&'t self, recipe: &'t Recipe) -> Option<&'t Terrain> {
        let cut = self.flooded.as_deref().map(Flooded::ground);
        cut.or_else(|| recipe.loaded()).or(self.floor.land.as_ref())
    }

    /// Build a recipe's collision, taking what stands unchanged from an earlier build.
    pub(crate) fn compile(recipe: &Recipe, floor: Floor, earlier: &Self) -> Result<Self> {
        let flooded = flooded(recipe, &floor, earlier.flooded.as_ref())?;
        let (layer, mut solid) = (floor.layer, floor.solid());
        // What water cut is what is stood on, so a level whose water goes builds the ground it had
        // before.
        let cut = flooded.as_ref().map(|flooded| flooded.ground().clone());
        if let (Some(Solid::Terrain(land, _)), Some(cut)) = (&mut solid, &cut) {
            land.clone_from(cut);
        }
        let mut out = Self {
            floor,
            flooded,
            ..Self::default()
        };
        out.woods = plants::woods(
            recipe,
            out.ground(recipe),
            out.flooded.as_deref(),
            &earlier.woods,
        )?;
        let mut bounds: Option<Bounds3d> = None;
        let mut next = 0;
        if let (Some(layer), Some(solid)) = (layer, solid) {
            let bit = out.bit(layer.layer)?;
            let fixed = match (earlier.kept(&solid, bit, None, None, &mut next), &solid) {
                (Some(fixed), _) => Ok(fixed),
                (None, Solid::Terrain(land, _)) => {
                    let field = land.field(true);
                    field.and_then(|field| PieceBuilder::default().heightfield(bit, field))
                }
                (None, _) => {
                    let half = Number::from_i32(thrum_sim3d::DOMAIN_BOUND);
                    let [x, y, z] = Vector3::AXES;
                    let edges = [x * half, y * Number::from_i32(FLOOR_DEPTH), z * half];
                    let middle = point(vec3(0, -FLOOR_DEPTH, 0));
                    PieceBuilder::default().solid_box(bit, middle, edges)
                }
            };
            out.sources.push(Source {
                solid,
                feel: layer.feel,
                bit,
                fixed: fixed.map_err(|error| refused("the scene's ground", error.to_string()))?,
                entry: None,
                inside: None,
                wood: None,
            });
        }
        for (entry, piece) in recipe.pieces.iter().enumerate() {
            let Some(layer) = piece.solid.layer() else {
                continue;
            };
            if matches!(piece.solid, Solid::Terrain(..)) && out.floor.land.is_some() {
                return Err(refused(
                    "terrain",
                    "the scene's own ground is a Terrain already".to_owned(),
                )
                .made_in(piece.made));
            }
            let bit = out.bit(layer)?;
            let inside = match &piece.solid {
                Solid::Model(model, pose, _) => Some(Placed::new(model, *pose)),
                _ => None,
            };
            let solid = match (&piece.solid, &cut) {
                (Solid::Terrain(..), Some(cut)) => Solid::Terrain(cut.clone(), layer),
                (solid, _) => solid.clone(),
            };
            let wood = out.woods.iter().find(|(planting, _)| *planting == entry);
            let wood = wood.map(|(_, wood)| Arc::clone(wood));
            // A planting where nothing stands has no trunk, and some models are only to look at.
            if matches!(&piece.solid, Solid::Model(model, ..) if Placed::is_air(model))
                || wood.as_ref().is_some_and(|wood| wood.places().is_empty())
            {
                continue;
            }
            let known = earlier.kept(&solid, bit, wood.as_ref(), inside.as_ref(), &mut next);
            let fixed = match known {
                Some(fixed) => fixed,
                None => match &wood {
                    Some(wood) => wood
                        .trunks(bit)
                        .map_err(|error| refused("plants", error.to_string())),
                    None => build(&solid, bit, inside.as_ref()),
                }
                .map_err(|error| error.made_in(piece.made))?,
            };
            let (min, max) = fixed.world_bounds();
            let reach = Bounds3d::new(
                crate::space3d::from_point(min),
                crate::space3d::from_point(max),
            );
            bounds = Some(bounds.map_or(reach, |bounds| bounds.joined(reach)));
            out.sources.push(Source {
                solid,
                feel: piece.feel,
                bit,
                fixed,
                entry: Some(entry),
                inside,
                wood,
            });
        }
        out.bounds = bounds.unwrap_or_default();
        let pieces: Vec<_> = out
            .sources
            .iter()
            .map(|source| source.fixed.clone())
            .collect();
        out.index = FixedLevel::assemble(&pieces);
        Ok(out)
    }

    /// The number a layer has among this level's.
    fn bit(&mut self, layer: Layer) -> Result<u8> {
        let index = self
            .layers
            .iter()
            .position(|&known| known == layer)
            .unwrap_or_else(|| {
                self.layers.push(layer);
                self.layers.len() - 1
            });
        u8::try_from(index)
            .ok()
            .filter(|&bit| bit < 64)
            .ok_or_else(|| {
                Error::refused(
                    "T0609",
                    "level layers",
                    "the level's pieces are on more than 64 layers",
                    "Put pieces that are asked about together on one layer.",
                )
            })
    }

    /// The piece built before for a solid. Levels keep their order from one edit to the next, so
    /// the search begins after the piece it found last.
    fn kept(
        &self,
        solid: &Solid,
        bit: u8,
        wood: Option<&Arc<Wood>>,
        inside: Option<&Placed>,
        next: &mut usize,
    ) -> Option<Fixed> {
        let same = |source: &Source| {
            source.bit == bit
                && match (&source.inside, inside) {
                    // A save in a modelling program gives a model another surface.
                    (Some(known), Some(inside)) => known.same_surface(inside),
                    _ => true,
                }
                && match (&source.wood, wood) {
                    (Some(known), Some(wood)) => Arc::ptr_eq(known, wood),
                    _ => source.solid.same_shape(solid),
                }
        };
        let (before, after) = self.sources.split_at((*next).min(self.sources.len()));
        let found = match after.iter().position(same) {
            Some(ahead) => before.len() + ahead,
            None => before.iter().position(same)?,
        };
        *next = found + 1;
        Some(self.sources[found].fixed.clone())
    }

    fn mask(&self, filter: &Filter) -> u64 {
        self.layers
            .iter()
            .enumerate()
            .filter(|&(_, &layer)| filter.includes_layer(layer))
            .fold(0, |mask, (bit, _)| mask | 1 << bit)
    }
}

#[cfg_attr(feature = "dev", track_caller)]
pub(crate) fn full(limit: usize, what: &str) -> Error {
    Error::refused(
        "T0607",
        "level recipe",
        format!("all {limit} {what} are in use"),
        "Remove a piece or raise the scene's level_shapes limit.",
    )
}

/// How deep the scene's own ground reaches, in metres, as half its thickness.
const FLOOR_DEPTH: i32 = 64;

/// The most heights of a terrain in a multiplayer game. A player who joins is sent every one, in an
/// image of the world that a link closes on when it passes 4 MiB.
const SHARED_HEIGHTS: usize = 1_000_000;

/// The most heights of a terrain that water lies on: 1,024 cells a side.
const WET_HEIGHTS: usize = 1_025 * 1_025;

fn refused(object: &str, reason: String) -> Error {
    refused_with(
        object,
        reason,
        "Use finite shapes with a size, within 32,768 m of the origin on each axis.",
    )
}

fn refused_with(object: &str, reason: String, fix: &'static str) -> Error {
    Error::refused("T0609", format!("level collision, {object}"), reason, fix)
}

/// The ground of a level that has water, or none where nothing was poured.
fn flooded(
    recipe: &Recipe,
    floor: &Floor,
    earlier: Option<&Arc<Flooded>>,
) -> Result<Option<Arc<Flooded>>> {
    if recipe.waters().next().is_none() {
        return Ok(None);
    }
    let missing = |reason: String, fix: &'static str| {
        Err(Error::refused("T0622", "level water", reason, fix))
    };
    let loaded = recipe.loaded();
    if loaded.is_some() && floor.layer.is_some() && floor.land.is_none() {
        return missing(
            "the scene's own ground is level, and lies across every hollow that holds water"
                .to_owned(),
            "Take scene.ground(..) out: the terrain is the ground.",
        );
    }
    let Some(terrain) = loaded.or(floor.land.as_ref()) else {
        return missing(
            "the level has no terrain for its water to lie on".to_owned(),
            "Give the scene one: scene.ground(Terrain::flat(128).on(GROUND)).",
        );
    };
    terrain.check()?;
    if terrain.count() > WET_HEIGHTS {
        return missing(
            format!(
                "the terrain has {} heights, and water is laid over all of them at once, up to \
                 {WET_HEIGHTS}",
                terrain.count()
            ),
            "Use a terrain of at most 1,024 cells a side: fewer metres across, or larger cells.",
        );
    }
    flooded::of(terrain, recipe.waters(), earlier).map(Some)
}

fn build(solid: &Solid, bit: u8, inside: Option<&Placed>) -> Result<Fixed> {
    let invalid =
        |object: &'static str| move |error: SourceError| refused(object, error.to_string());
    match solid {
        Solid::Terrain(terrain, _) => {
            terrain.check()?;
            let field = terrain.field(false).map_err(invalid("terrain"))?;
            PieceBuilder::default()
                .heightfield(bit, field)
                .map_err(invalid("terrain"))
        }
        Solid::Box(centre, size, _) => {
            if [size.x, size.y, size.z].iter().any(|side| *side <= 0) {
                return Err(refused(
                    "box",
                    format!("size: {size:?} has a side of zero or less"),
                ));
            }
            let bound = Num::from(thrum_sim3d::DOMAIN_BOUND);
            if [centre.x, centre.y, centre.z]
                .iter()
                .any(|axis| axis.abs() > bound)
            {
                return Err(refused(
                    "box",
                    format!("center: {centre:?} is outside the world"),
                ));
            }
            let half = *size / 2;
            let edges = [vec3(half.x, 0, 0), vec3(0, half.y, 0), vec3(0, 0, half.z)];
            PieceBuilder::default()
                .solid_box(bit, point(*centre), edges.map(point))
                .map_err(invalid("box"))
        }
        Solid::Water(_) | Solid::Plants(_) | Solid::Lamp(..) | Solid::File(_) => {
            Err(refused("water", "it is not solid".to_owned()))
        }
        Solid::Model(..) => {
            let placed = inside.expect("a model has an inside");
            if let Some(fault) = placed.fault() {
                return Err(refused("model", fault.to_owned()));
            }
            placed.piece(bit).map_err(invalid("model"))
        }
    }
}

/// Built levels of the ticks a game can go back to, by what is solid in them.
#[derive(Default)]
pub(crate) struct Cache {
    pins: BTreeMap<u64, Vec<Held>>,
    builds: u64,
}

impl Cache {
    pub(crate) fn builds(&self) -> u64 {
        self.builds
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

    pub(crate) fn retain_tick(&mut self, tick: u64, recipe: &Arc<Recipe>, built: &Arc<Built>) {
        let retained = self.pins.entry(tick).or_default();
        if !retained
            .iter()
            .any(|prior| Arc::ptr_eq(&prior.built, built))
        {
            retained.push(Held {
                recipe: Arc::clone(recipe),
                built: Arc::clone(built),
            });
        }
    }

    /// Leave the level of the scene that ends, and lay the ground of the one that starts.
    pub(crate) fn enter(
        &mut self,
        tick: u64,
        state: &mut crate::runtime::State,
        (space3d, floor): (bool, Floor),
    ) -> Result {
        state.space3d = space3d;
        let Held { recipe, built } = &mut state.level3d;
        let used = recipe.used();
        if used {
            self.retain_tick(tick, recipe, built);
            Arc::make_mut(recipe).leave();
        }
        if used || built.floor != floor {
            *built = Arc::new(Built::compile(recipe, floor, &Built::default())?);
        }
        Ok(())
    }

    fn build(&mut self, recipe: &Recipe, earlier: &Built) -> Result<Arc<Built>> {
        let same = |Held {
                        recipe: held,
                        built,
                    }: &&Held| {
            built.floor == earlier.floor && held.pieces == recipe.pieces
        };
        if let Some(Held { built, .. }) = self.pins.values().rev().flatten().find(same) {
            return Ok(Arc::clone(built));
        }
        self.builds += 1;
        Ok(Arc::new(Built::compile(
            recipe,
            earlier.floor.clone(),
            earlier,
        )?))
    }
}

/// A closed, axis-aligned box in space.
#[derive(Data, Copy, Default)]
/// ```
/// use thrum::prelude::*;
/// let room = Bounds3d::new(vec3(-2, 0, -2), vec3(2, 3, 2));
/// assert!(room.contains(Vec3::UP));
/// ```
pub struct Bounds3d {
    /// Corner of least x, y and z.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Bounds3d::centered(Vec3::ZERO, vec3(4, 2, 4)).min, vec3(-2, -1, -2));
    /// ```
    pub min: Vec3,
    /// Corner of greatest x, y and z.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Bounds3d::centered(Vec3::ZERO, vec3(4, 2, 4)).max, vec3(2, 1, 2));
    /// ```
    pub max: Vec3,
}

impl Bounds3d {
    /// Make a box from its two corners.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Bounds3d::new(Vec3::ZERO, vec3(2, 2, 2)).center(), vec3(1, 1, 1));
    /// ```
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// Make a box of a full size about the given point.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Bounds3d::centered(vec3(1, 2, 3), vec3(4, 4, 4)).center(), vec3(1, 2, 3));
    /// ```
    pub fn centered(centre: Vec3, size: Vec3) -> Self {
        Self::new(centre - size / 2, centre + size / 2)
    }

    /// The centre of the box.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Bounds3d::new(vec3(0, 2, 0), vec3(4, 4, 2)).center(), vec3(2, 3, 1));
    /// ```
    pub fn center(self) -> Vec3 {
        (self.min + self.max) / 2
    }

    /// Whether this point lies within the closed box.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(!Bounds3d::new(Vec3::ZERO, vec3(2, 2, 2)).contains(vec3(1, 3, 1)));
    /// ```
    pub fn contains(self, point: Vec3) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
            && point.z >= self.min.z
            && point.z <= self.max.z
    }

    fn joined(self, other: Self) -> Self {
        let pick = |a: Vec3, b: Vec3, of: fn(Num, Num) -> Num| {
            vec3(of(a.x, b.x), of(a.y, b.y), of(a.z, b.z))
        };
        Self::new(
            pick(self.min, other.min, Num::min),
            pick(self.max, other.max, Num::max),
        )
    }
}

/// Read-only queries of a scene's fixed 3D collision.
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn walk(level: Level3d, mover: Single<(&mut Transform3d, &Collider3d)>, tick: Tick) {
///     let (at, shape) = mover.into_inner();
///     let moved = level.move_shape(at.position, shape, vec3(0, -1, -4) * tick.dt()).on(GROUND);
///     at.follow(&moved);
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Level3d<'t> {
    built: &'t Built,
    recipe: &'t Recipe,
    requests: Option<&'t Mutex<Requests>>,
    dt: Num,
}

impl<'t> Level3d<'t> {
    pub(crate) const fn view(
        built: &'t Built,
        recipe: &'t Recipe,
        requests: Option<&'t Mutex<Requests>>,
        dt: Num,
    ) -> Self {
        Self {
            built,
            recipe,
            requests,
            dt,
        }
    }

    /// Advance a character's own collider against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn walk(level: Level3d, from: Vec3, shape: &Collider3d, step: Vec3) -> Vec3 {
    ///     level.move_shape(from, shape, step).on(GROUND).position
    /// }
    /// ```
    pub fn move_shape(&self, from: Vec3, shape: &Collider3d, step: Vec3) -> Move3d<'t> {
        Move3d::fixed(*self, from, shape, step)
    }

    /// Whether a character stands on the level here: with a floor underfoot that its default
    /// move would walk on, on any layer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn can_jump(level: Level3d, at: &Transform3d, shape: &Collider3d) -> bool {
    ///     level.standing(at.position, shape)
    /// }
    /// ```
    pub fn standing(&self, at: Vec3, shape: &Collider3d) -> bool {
        self.move_shape(at, shape, Vec3::ZERO).stands()
    }

    /// Cast a ray against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn clear(level: Level3d, to: Vec3) -> bool { level.ray(Vec3::ZERO, to).first_hit().is_none() }
    /// ```
    pub fn ray(&self, from: Vec3, to: Vec3) -> Swept3d<'t> {
        Swept3d::fixed(*self, "Level3d::ray", from, to, None)
    }

    /// Sweep a ball against the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(level: Level3d, to: Vec3) -> bool { level.sweep_sphere(Vec3::ZERO, to, 0.25).first_hit().is_some() }
    /// ```
    pub fn sweep_sphere(&self, from: Vec3, to: Vec3, radius: impl Into<Num>) -> Swept3d<'t> {
        Swept3d::fixed(
            *self,
            "Level3d::sweep_sphere",
            from,
            to,
            Some(radius.into()),
        )
    }

    /// Find the pieces of the level touching the given shape.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAVA: Layer = Layer::new("lava");
    /// fn burns(level: Level3d, at: Vec3, shape: &Collider3d) -> bool {
    ///     level.touching(at, shape).on(LAVA).any()
    /// }
    /// ```
    pub fn touching(&self, at: Vec3, shape: &Collider3d) -> FoundPieces3d<'t> {
        let pose = Transform3d::from(at);
        FoundPieces3d {
            level: *self,
            solids: shape
                .parts()
                .iter()
                .map(|part| (part.placed(pose), part.centre(pose)))
                .collect(),
            filter: Filter::default(),
        }
    }

    /// Find the first solid layer at a point in recipe order. Under a terrain is solid.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn buried(level: Level3d, at: Vec3) -> bool { level.solid_at(at).is_some() }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn solid_at(&self, point: Vec3) -> Option<Layer> {
        let mut first: Option<usize> = None;
        self.near(
            crate::space3d::ball(point, Num::ZERO),
            point,
            u64::MAX,
            Num::ZERO,
            |piece| {
                first = Some(first.map_or(piece, |known| known.min(piece)));
            },
        );
        first.map(|piece| self.layer_of(piece))
    }

    /// What the ground is made of at a point, whatever its height: the soil there is most of. Nothing
    /// off the [`Terrain`], or where the scene has none.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn grip(level: Level3d, wheel: Vec3) -> Num {
    ///     if level.soil_at(wheel) == Some(SoilAsset::MUD) { num(0.5) } else { num(1.0) }
    /// }
    /// ```
    pub fn soil_at(&self, point: Vec3) -> Option<SoilAsset> {
        if let Some(flooded) = &self.built.flooded {
            return flooded.ground().soil_at(point);
        }
        let loaded = self.recipe.pieces.iter().rev().find_map(|piece| {
            let Solid::Terrain(terrain, _) = &piece.solid else {
                return None;
            };
            terrain.soil_at(point)
        });
        loaded.or_else(|| self.built.floor.land.as_ref()?.soil_at(point))
    }

    /// Height of the highest solid at these coordinates, on any layer. Nothing where there is no
    /// ground.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn drop_to_ground(level: Level3d, at: &mut Transform3d) {
    ///     if let Some(y) = level.ground_height(at.position.x, at.position.z) { at.position.y = y; }
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn ground_height(&self, x: impl Into<Num>, z: impl Into<Num>) -> Option<Num> {
        let (x, z) = (x.into(), z.into());
        match self.built.index.ground_height(x.0, z.0, u64::MAX) {
            Ok(height) => height.map(Num),
            Err(error) => {
                self.refuse(crate::space3d::query_error(
                    "Level3d::ground_height",
                    "x or z",
                    error,
                ));
                None
            }
        }
    }

    /// Locate the only occurrence of a mark. If it is missing or repeated, the tick is refused.
    ///
    /// # Panics
    /// A mark is missing or repeated when called outside a rule.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const START: Mark = Mark::new("start");
    /// fn start(level: Level3d) -> Vec3 { level.mark(START) }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn mark(&self, mark: Mark) -> Vec3 {
        let mut marks = self.marks(mark);
        if let (Some(one), None) = (marks.next(), marks.next()) {
            return one;
        }
        let error = Error::refused(
            "T0608",
            format!("mark {mark:?}"),
            format!(
                "found {} occurrences where exactly one is required",
                self.marks(mark).count()
            ),
            "Set exactly one such mark with LevelMut3d::set_mark, or read Level3d::marks.",
        );
        assert!(self.requests.is_some(), "{error}");
        self.refuse(error);
        Vec3::ZERO
    }

    /// Visit occurrences of a mark in the order they were set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const FLAG: Mark = Mark::new("flag");
    /// fn flags(level: Level3d) -> usize { level.marks(FLAG).count() }
    /// ```
    pub fn marks(&self, mark: Mark) -> impl Iterator<Item = Vec3> + 't {
        self.mark_poses(mark).map(|pose| pose.position)
    }

    /// Visit occurrences of a mark with how each is turned, as an empty of a level file is. A mark
    /// that a rule set is not turned.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const POST: Mark = Mark::new("Post");
    /// fn posts(level: Level3d, mut entities: Entities) {
    ///     for pose in level.mark_poses(POST) { entities.spawn((pose, Model::cylinder(0.4, 2))); }
    /// }
    /// ```
    pub fn mark_poses(&self, mark: Mark) -> impl Iterator<Item = Transform3d> + 't {
        self.recipe
            .every_mark()
            .filter(move |(known, _)| *known == mark)
            .map(|(_, pose)| pose)
    }

    /// The layers something here is solid on.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(crate) fn layers(&self) -> &'t [Layer] {
        &self.built.layers
    }

    /// Every mark, with the name it was made with.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(crate) fn every_mark(&self) -> impl Iterator<Item = (Mark, Vec3)> + 't {
        self.recipe
            .every_mark()
            .map(|(mark, pose)| (mark, pose.position))
    }

    /// Bounds of the solid pieces a rule has added. The scene's own ground has none.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn far_edge(level: Level3d) -> Num { level.bounds().max.x }
    /// ```
    pub const fn bounds(&self) -> Bounds3d {
        self.built.bounds
    }

    /// Number of pieces in the level, drawn or solid.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn empty(level: Level3d) -> bool { level.piece_count() == 0 }
    /// ```
    pub const fn piece_count(&self) -> usize {
        self.recipe.pieces.len()
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn refuse(&self, error: Error) {
        if let Some(requests) = self.requests {
            requests
                .lock()
                .expect("level request")
                .error
                .get_or_insert(error.here());
        }
    }

    pub(crate) const fn dt(&self) -> Num {
        self.dt
    }

    /// The level and the layers a filter selects in it, for a move.
    pub(crate) fn fixed(&self, filter: &Filter) -> (&'t FixedLevel, u64) {
        (&self.built.index, self.built.mask(filter))
    }

    /// Whether the scene's own ground is on these layers, and the bounds of every other solid
    /// piece that is.
    pub(crate) fn stands(
        &self,
        filter: &Filter,
    ) -> (bool, impl Iterator<Item = [Vector3; 2]> + 't) {
        let mask = self.built.mask(filter);
        let on = move |source: &&Source| mask & (1 << source.bit) != 0;
        let mut own = self
            .built
            .sources
            .iter()
            .filter(|source| source.entry.is_none());
        let pieces = self.built.sources.iter().filter(on);
        (
            own.any(|source| on(&source)),
            pieces
                .filter(|source| source.entry.is_some())
                .map(|source| {
                    let (min, max) = source.fixed.world_bounds();
                    [min, max]
                }),
        )
    }

    /// Whether a level file brought some of it.
    pub(crate) fn has_file(&self) -> bool {
        self.recipe.files().next().is_some()
    }

    /// Every mark's place, whatever its name.
    pub(crate) fn all_marks(&self) -> Vec<Vec3> {
        self.recipe
            .every_mark()
            .map(|(_, pose)| pose.position)
            .collect()
    }

    /// The bounds of every solid piece that stands in only one of two levels.
    pub(crate) fn changed_places(&self, after: &Level3d<'_>) -> Vec<[Vector3; 2]> {
        if std::ptr::eq(self.built, after.built) {
            return Vec::new();
        }
        // Ground that water cut is other ground, whose piece keeps its handle.
        let named = |level: &Level3d<'_>| -> BTreeMap<(u64, u128), [Vector3; 2]> {
            let pieces = level.built.sources.iter().filter_map(|source| {
                let (min, max) = source.fixed.world_bounds();
                // The scene's own ground is as large as the world, and does not change but by water.
                let ground = match (&source.solid, &source.wood) {
                    (_, Some(wood)) => wood.key(),
                    (Solid::Terrain(terrain, _), _) if level.built.flooded.is_some() => {
                        terrain.id()
                    }
                    _ => 0,
                };
                let id = match source.entry {
                    Some(entry) => level.recipe.pieces[entry].id.0,
                    None if ground != 0 => 0,
                    None => return None,
                };
                Some(((id, ground), [min, max]))
            });
            pieces.collect()
        };
        let [before, after] = [named(self), named(after)];
        // What a file or a reload changed keeps its name, and stands somewhere else.
        let gone = before
            .iter()
            .filter(|(name, at)| after.get(name) != Some(at));
        let new = after
            .iter()
            .filter(|(name, at)| before.get(name) != Some(at));
        gone.chain(new).map(|(_, &bounds)| bounds).collect()
    }

    /// The level's collision, and the name of each of its pieces, zero for the scene's own
    /// ground. A piece that changes is another piece with another name.
    pub(crate) fn pieces(&self) -> (&'t FixedLevel, impl Iterator<Item = u64> + 't) {
        let names = &self.recipe.pieces;
        let cut = self.built.flooded.is_some();
        let name = move |source: &Source| match (&source.solid, source.entry) {
            // No handle is so high, because they are given from the first.
            (Solid::Terrain(terrain, _), _) if cut => terrain.low_id() | 1 << 63,
            // Water may take some of its plants away.
            (Solid::Plants(_), _) if cut => {
                source.wood.as_ref().map_or(0, |wood| wood.low_key()) | 1 << 63
            }
            (_, None) => 0,
            // A save changes a piece of a file, which is then another piece.
            (_, Some(entry)) => match names[entry].from {
                Some(from) => names[entry].id.0 | (from.print >> 33) << 32,
                None => names[entry].id.0,
            },
        };
        (&self.built.index, self.built.sources.iter().map(name))
    }

    /// What each piece of the level's collision is to a body that touches it, in the order of
    /// [`Self::pieces`].
    pub(crate) fn feels(&self) -> impl Iterator<Item = Feel> + 't {
        self.built.sources.iter().map(|source| source.feel)
    }

    /// Whether these layers, or every one, stand between an ear and a thing that sounds. The line
    /// ends short of the thing. A box or model that holds the thing lets it through, because
    /// that is what sounds; ground never does.
    pub(crate) fn blocks(&self, ear: Vec3, to: Vec3, thing: Vec3, walls: Option<&Layers>) -> bool {
        let filter = Filter {
            layers: walls.cloned(),
            except: None,
        };
        let mut blocked = false;
        // A line that leaves the world meets nothing.
        let _outside = self.each_ray(point(ear), point(to - ear), &filter, |piece, _, _| {
            blocked |= !self.holds(piece, thing);
        });
        blocked
    }

    fn holds(&self, piece: usize, thing: Vec3) -> bool {
        let source = &self.built.sources[piece];
        match (&source.solid, &source.inside) {
            (Solid::Box(centre, size, _), _) if source.entry.is_some() => {
                Bounds3d::centered(*centre, *size).contains(thing)
            }
            (_, Some(placed)) => placed.holds(thing),
            _ => source.wood.as_ref().is_some_and(|wood| wood.holds(thing)),
        }
    }

    pub(crate) fn layer_of(&self, piece: usize) -> Layer {
        self.built.layers[usize::from(self.built.sources[piece].bit)]
    }

    pub(crate) fn each_ray(
        &self,
        from: Vector3,
        motion: Vector3,
        filter: &Filter,
        mut hit: impl FnMut(usize, Layer, Contact),
    ) -> std::result::Result<(), QueryError> {
        let (index, mask) = self.fixed(filter);
        index.each_ray(from, motion, mask, |found| {
            hit(
                found.id.piece,
                self.layer_of(found.id.piece),
                found.hit.into(),
            );
        })
    }

    pub(crate) fn each_sweep(
        &self,
        shape: Shape,
        motion: Vector3,
        filter: &Filter,
        mut hit: impl FnMut(usize, Layer, Contact),
    ) -> std::result::Result<(), QueryError> {
        let (index, mask) = self.fixed(filter);
        index.each_sweep(shape, motion, mask, |found| {
            hit(
                found.id.piece,
                self.layer_of(found.id.piece),
                found.hit.into(),
            );
        })
    }

    /// Whether a solid piece is seen as well. A box that a rule adds is not.
    pub(crate) fn drawn(&self, piece: usize) -> bool {
        let source = &self.built.sources[piece];
        let seen = match &source.solid {
            Solid::Box(..) => false,
            Solid::Model(model, ..) => !model.stance.unseen,
            _ => true,
        };
        source.entry.is_none() || seen
    }

    /// How much of the way between two points a ball can go before it meets something that is both
    /// solid and drawn, from none to one.
    pub(crate) fn clear_way(&self, from: Vec3, to: Vec3, radius: Num) -> Num {
        let mut way = Num::ONE;
        // A view from outside the world has nothing to meet.
        let _ = self.built.index.each_approach(
            crate::space3d::ball(from, radius),
            point(to - from),
            u64::MAX,
            |found| {
                if self.drawn(found.id.piece) {
                    way = way.min(Num(found.hit));
                }
            },
        );
        way
    }

    /// Give each piece on these layers that a shape is near or whose inside holds its centre.
    /// A piece can be given more than once.
    #[cfg_attr(feature = "dev", track_caller)]
    fn near(&self, shape: Shape, centre: Vec3, mask: u64, gap: Num, mut found: impl FnMut(usize)) {
        let index = &self.built.index;
        if let Err(error) = index.each_near(shape, gap.0, mask, |id| found(id.piece)) {
            self.refuse(crate::space3d::query_error(
                "Level3d::touching",
                "at or shape",
                error,
            ));
            return;
        }
        let at = point(centre);
        for (piece, source) in self.built.sources.iter().enumerate() {
            if mask & 1 << source.bit == 0 || !source.may_hold(at) {
                continue;
            }
            let holds = match (&source.solid, &source.inside) {
                (Solid::Terrain(terrain, _), _) => {
                    let over = terrain.surface(centre);
                    over.is_some_and(|height| centre.y <= height)
                }
                (_, Some(placed)) => placed.holds(centre),
                _ => source.wood.as_ref().is_some_and(|wood| wood.holds(centre)),
            };
            if holds {
                found(piece);
            }
        }
    }
}

/// A piece of the level found by an overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
///
/// ```
/// use thrum::prelude::*;
/// const LAVA: Layer = Layer::new("lava");
/// fn is_lava(found: thrum::Touched3d) -> bool { found.layer == LAVA }
/// ```
pub struct Touched3d {
    /// The piece a rule added, or nothing for the scene's own ground.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn piece(found: thrum::Touched3d) -> Option<LevelPiece> { found.piece }
    /// ```
    pub piece: Option<LevelPiece>,
    /// The solid layer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn layer(found: thrum::Touched3d) -> Layer { found.layer }
    /// ```
    pub layer: Layer,
}

/// Pieces of the level covered by an overlap, optionally filtered by layer.
///
/// ```
/// use thrum::prelude::*;
/// fn count(found: thrum::FoundPieces3d) -> usize { found.iter().count() }
/// ```
pub struct FoundPieces3d<'t> {
    level: Level3d<'t>,
    solids: SmallVec<[(Shape, Vec3); 8]>,
    filter: Filter,
}

impl FoundPieces3d<'_> {
    /// Search the selected layers.
    #[must_use]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAVA: Layer = Layer::new("lava");
    /// fn danger(found: thrum::FoundPieces3d) -> bool { found.on(LAVA).any() }
    /// ```
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.filter.layers = Some(layers.into());
        self
    }

    /// Whether the shape touches any matching piece.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blocked(found: thrum::FoundPieces3d) -> bool { found.any() }
    /// ```
    pub fn any(&self) -> bool {
        self.first().is_some()
    }

    /// First matching piece in recipe order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn first(found: thrum::FoundPieces3d) -> Option<thrum::Touched3d> { found.first() }
    /// ```
    pub fn first(&self) -> Option<Touched3d> {
        self.iter().next()
    }

    /// Visit matching pieces in recipe order, each once.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn count(found: thrum::FoundPieces3d) -> usize { found.iter().count() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Touched3d> + use<> {
        let mask = self.level.built.mask(&self.filter);
        let mut pieces = SmallVec::<[usize; 8]>::new();
        for &(shape, centre) in &self.solids {
            self.level.near(shape, centre, mask, skin(), |piece| {
                if !pieces.contains(&piece) {
                    pieces.push(piece);
                }
            });
        }
        pieces.sort_unstable();
        let found: SmallVec<[Touched3d; 8]> = pieces
            .into_iter()
            .map(|piece| Touched3d {
                piece: self.level.built.sources[piece]
                    .entry
                    .and_then(|entry| self.level.recipe.pieces.get(entry))
                    .map(|piece| piece.id),
                layer: self.level.layer_of(piece),
            })
            .collect();
        found.into_iter()
    }
}

impl IntoIterator for FoundPieces3d<'_> {
    type Item = Touched3d;
    type IntoIter = std::vec::IntoIter<Touched3d>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter().collect::<Vec<_>>().into_iter()
    }
}

/// A level as the world, a rule or a space holds it: the recipe, which is the world's state, and
/// the collision built from it.
#[derive(Clone)]
pub(crate) struct Held {
    pub(crate) recipe: Arc<Recipe>,
    built: Arc<Built>,
}

// The recipe alone is state: building it again never changes the world.
impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        self.recipe == other.recipe
    }
}

static EMPTY: LazyLock<Held> = LazyLock::new(|| Held {
    recipe: Arc::default(),
    built: Arc::default(),
});

impl Default for Held {
    fn default() -> Self {
        EMPTY.clone()
    }
}

impl Held {
    /// A recipe with its collision, built from nothing.
    pub(crate) fn build(recipe: Recipe, floor: Floor) -> Result<Self> {
        let built = Arc::new(Built::compile(&recipe, floor, &Built::default())?);
        Ok(Self {
            recipe: Arc::new(recipe),
            built,
        })
    }

    /// Nothing but the scene's own ground, with names from the first.
    #[cfg(feature = "dev")]
    pub(crate) fn clear(&mut self) -> Result {
        *self = Self::build(Recipe::default(), self.built.floor.clone())?;
        Ok(())
    }

    /// Whether the two worlds have the same level.
    #[cfg(feature = "multiplayer")]
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.recipe, &other.recipe) || self.recipe.same_recipe(&other.recipe)
    }

    /// The hills this level stands on or was given, for the picture: a loaded terrain with soils, or
    /// else the scene's own. Water has cut either.
    pub(crate) fn land(&self) -> Option<&Terrain> {
        let own = self.built.floor.land.as_ref();
        if let Some(flooded) = &self.built.flooded {
            let ground = flooded.ground();
            return (own.is_some() || ground.whole().is_none()).then_some(ground);
        }
        let loaded = self.drawn().find_map(|(_, drawn)| match drawn {
            Drawn::Terrain(terrain) if terrain.whole().is_none() => Some(terrain),
            _ => None,
        });
        loaded.or(own)
    }

    /// What was found wrong with a function of heights since it was first asked.
    pub(crate) fn fault(&self) -> Option<Error> {
        let floor = self.built.floor.land.iter();
        let loaded = self
            .recipe
            .pieces
            .iter()
            .filter_map(|piece| match &piece.solid {
                Solid::Terrain(terrain, _) => Some(terrain),
                _ => None,
            });
        floor.chain(loaded).find_map(Terrain::found)
    }

    pub(crate) fn view<'t>(
        &'t self,
        requests: Option<&'t Mutex<Requests>>,
        dt: Num,
    ) -> Level3d<'t> {
        Level3d::view(&self.built, &self.recipe, requests, dt)
    }
}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// let _scratch = <Level3d as thrum::__derive::Param>::State::default();
/// ```
#[derive(Default)]
pub struct Level3dLoan {
    held: Held,
    requests: Option<Arc<Mutex<Requests>>>,
    dt: Num,
}

// SAFETY: Only the immutable compiled collision is lent for the rule.
#[expect(unsafe_code, reason = "trusted SDK fixed-collision adapter")]
unsafe impl Param for Level3d<'_> {
    type State = Level3dLoan;
    type Item<'t> = Level3d<'t>;

    fn describe(_: &str, _: &mut ParameterList) {}
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.held = context.candidate.state.level3d.clone();
        state.requests = Some(Arc::clone(&context.candidate.requests));
        state.dt = context.tick.dt();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        state.held.view(state.requests.as_deref(), state.dt)
    }
    fn journal(state: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        *state = Level3dLoan::default();
        Ok(())
    }
}
impl ReadOnly for Level3d<'_> {}

#[doc(hidden)]
#[derive(Default)]
struct Level3dEdits(Option<Recipe>);

#[doc(hidden)]
#[derive(Default)]
///
/// ```
/// use thrum::prelude::*;
/// let _scratch = <LevelMut3d as thrum::__derive::Param>::State::default();
/// ```
pub struct Level3dEditLoan {
    edits: Level3dEdits,
    prior: Arc<Recipe>,
    limit: usize,
    tick: u64,
    shared: bool,
    requests: Arc<Mutex<Requests>>,
}

/// Edit a scene's 3D level at the rule barrier.
///
/// ```
/// use thrum::prelude::*;
/// const SOLID: Layer = Layer::new("solid");
/// fn build(mut level: LevelMut3d) {
///     level.add(Model::cuboid(4, 1, 4), vec3(0, 0.5, -6), SOLID);
///     level.place(Model::sphere(0.5), vec3(3, 0.5, 0));
///     level.add_box(vec3(0, 2, 10), vec3(20, 4, 1), SOLID);
/// }
/// ```
pub struct LevelMut3d<'t> {
    edits: &'t mut Level3dEdits,
    prior: &'t Recipe,
    limit: usize,
    /// Whether other machines may join the world.
    shared: bool,
    requests: &'t Mutex<Requests>,
}

impl LevelMut3d<'_> {
    fn recipe(&mut self) -> &mut Recipe {
        self.edits.0.get_or_insert_with(|| self.prior.clone())
    }

    /// Take another level's place, names and all.
    #[cfg(feature = "dev")]
    pub(crate) fn become_level(&mut self, level: Recipe) {
        *self.recipe() = level;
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
    fn full(&self, what: &str) {
        self.refuse(full(self.limit, what));
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn push(&mut self, solid: Solid, feel: Feel) -> LevelPiece {
        if let Some(why) = feel.fault() {
            self.refuse(refused_with("piece", why, Feel::FIX));
            return LevelPiece(0);
        }
        let limit = self.limit;
        let recipe = self.recipe();
        if recipe.pieces.iter().filter(|piece| piece.coded()).count() >= limit {
            self.full("piece slots");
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
            made,
            feel,
            from: None,
        });
        id
    }

    /// Add a model that is drawn and solid, by its real shape. The layer says how slippery and how
    /// bouncy it is, as `TRACK.friction(0.02)`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const SOLID: Layer = Layer::new("solid");
    /// fn ramp(mut level: LevelMut3d) -> LevelPiece {
    ///     let slope = Transform3d::at(0, 1, -6).facing(vec3(0, 1, -3));
    ///     level.add(Model::cuboid(3, 0.2, 8).material(Color::GREY), slope, SOLID)
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn add(
        &mut self,
        model: Model,
        pose: impl Into<Transform3d>,
        layer: impl Into<SolidLayer>,
    ) -> LevelPiece {
        let SolidLayer { layer, feel } = layer.into();
        self.push(Solid::Model(model, pose.into(), Some(layer)), feel)
    }

    /// Add a model that is drawn and not solid.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bush(mut level: LevelMut3d) -> LevelPiece {
    ///     level.place(Model::sphere(0.6).material(Color::hex(0x4f7a3a)), vec3(4, 0.4, 2))
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn place(&mut self, model: Model, pose: impl Into<Transform3d>) -> LevelPiece {
        let pose = pose.into();
        if let Some(fault) = Placed::new(&model, pose).fault() {
            self.refuse(refused("model", fault.to_owned()));
            return LevelPiece(0);
        }
        self.push(Solid::Model(model, pose, None), Feel::default())
    }

    /// Add a box that is solid and not drawn, by its centre and full size.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const EDGE: Layer = Layer::new("edge");
    /// fn fence(mut level: LevelMut3d) -> LevelPiece {
    ///     level.add_box(vec3(0, 5, -20), vec3(40, 10, 1), EDGE)
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn add_box(
        &mut self,
        center: Vec3,
        size: Vec3,
        layer: impl Into<SolidLayer>,
    ) -> LevelPiece {
        let SolidLayer { layer, feel } = layer.into();
        self.push(Solid::Box(center, size, layer), feel)
    }

    /// Replace the level with a terrain, drawn and solid. Pour water and plant after it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn hill(mut level: LevelMut3d) {
    ///     level.load(&Terrain::from_heights([[0, 0, 0], [0, 2, 0], [0, 0, 0]], 8), GROUND);
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn load(&mut self, terrain: &Terrain, layer: impl Into<SolidLayer>) -> LevelPiece {
        let prior = self.prior.next;
        let laid = self.recipe().pieces.iter().find_map(|piece| {
            Some(match &piece.solid {
                _ if piece.id.0 <= prior => return None,
                Solid::Water(_) => (
                    "level water",
                    "load clears the level, and this rule has already poured water into it",
                    "Load the terrain first, and pour after it.",
                ),
                Solid::Plants(_) => (
                    "level plants",
                    "load clears the level, and this rule has already planted on it",
                    "Load the terrain first, and plant after it.",
                ),
                _ => return None,
            })
        });
        if let Some((object, reason, fix)) = laid {
            self.refuse(Error::refused("T0622", object, reason, fix));
            return LevelPiece(0);
        }
        let (width, depth) = terrain.size();
        if self.shared && width * depth > SHARED_HEIGHTS {
            self.refuse(refused_with(
                "terrain",
                format!("heights: {width} by {depth} are too many to send to a player who joins"),
                "Use at most 1,000 by 1,000 heights in a multiplayer game, further apart.",
            ));
            return LevelPiece(0);
        }
        self.clear();
        let SolidLayer { layer, feel } = layer.into();
        self.push(Solid::Terrain(terrain.clone(), layer), feel)
    }

    /// Name a place. A mark can name several, and setting one where it already is does nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const SHRINE: Mark = Mark::new("shrine");
    /// fn site(mut level: LevelMut3d) { level.set_mark(SHRINE, vec3(12, 0, -4)); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn set_mark(&mut self, mark: Mark, point: Vec3) {
        if !finite(point) {
            self.refuse(refused("mark", format!("point: {point:?} is not a place")));
            return;
        }
        let limit = self.limit;
        let recipe = self.recipe();
        if recipe.marks.contains(&(mark, point)) {
            return;
        }
        if recipe.marks.len() >= limit {
            self.full("mark slots");
            return;
        }
        recipe.marks.push((mark, point));
    }

    /// Remove a live piece once. The recipe slot is immediately reusable.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn open(mut level: LevelMut3d, gate: LevelPiece) -> bool { level.remove(gate) }
    /// ```
    pub fn remove(&mut self, piece: LevelPiece) -> bool {
        let recipe = self.recipe();
        let Some(index) = recipe.pieces.iter().position(|entry| entry.id == piece) else {
            return false;
        };
        recipe.pieces.remove(index);
        true
    }

    /// Clear the terrain, pieces and marks from the level. The scene's own ground stays, and what
    /// its level file brought.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn empty(mut level: LevelMut3d) { level.clear(); }
    /// ```
    pub fn clear(&mut self) {
        let recipe = self.recipe();
        recipe.pieces.retain(|piece| !piece.coded());
        recipe.marks.clear();
    }
}

// SAFETY: Each invocation lends only its own exclusive edit batch.
#[expect(unsafe_code, reason = "trusted SDK level edit adapter")]
unsafe impl Param for LevelMut3d<'_> {
    type State = Level3dEditLoan;
    type Item<'t> = LevelMut3d<'t>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<Level3dEdits>(name);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        let candidate = context.candidate;
        state.edits.0 = None;
        state.prior.clone_from(&candidate.state.level3d.recipe);
        state.limit = candidate.level_limit;
        state.tick = context.tick.number().0;
        state.shared = candidate.seat_limit.is_some();
        state.requests.clone_from(&candidate.requests);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        LevelMut3d {
            edits: &mut state.edits,
            prior: &state.prior,
            limit: state.limit,
            shared: state.shared,
            requests: &state.requests,
        }
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        let Some(recipe) = state.edits.0.take() else {
            return Ok(());
        };
        let candidate = &mut *context.candidate;
        let Held {
            recipe: held,
            built: prior,
        } = candidate.state.level3d.clone();
        if recipe == *held {
            return Ok(());
        }
        let built = if recipe.pieces == held.pieces {
            Arc::clone(&prior)
        } else {
            candidate.level3d_cache.build(&recipe, &prior)?
        };
        let recipe = Arc::new(recipe);
        if !Arc::ptr_eq(&built, &prior) {
            let cache = &mut candidate.level3d_cache;
            if held.used() {
                cache.retain_tick(state.tick, &held, &prior);
            }
            cache.retain_tick(state.tick, &recipe, &built);
        }
        let after = Held { recipe, built };
        if !Arc::ptr_eq(&after.built, &prior) {
            let before = Held {
                recipe: held,
                built: prior,
            };
            let [before, after] = [&before, &after].map(|held| held.view(None, Num::ZERO));
            candidate.state.resources.level3d_changed(&before, &after);
        }
        candidate.state.level3d = after;
        Ok(())
    }
}

pub(crate) fn edits(signature: &crate::rule::access::Signature) -> bool {
    use crate::rule::access::Parameter;
    use std::any::TypeId;
    signature.0.iter().any(|parameter| {
        matches!(parameter,
        Parameter::Exclusive(_, access) if access.id == TypeId::of::<Level3dEdits>())
    })
}
