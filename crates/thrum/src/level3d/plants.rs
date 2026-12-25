//! Trees, bushes and stones that a rule scatters over a level's terrain, and where each stands.
//!
//! A level keeps only what the rule asked for. [`Wood::of`] works the places out from it and the
//! ground, the same on every machine. One plant may stand in each square of a lattice that starts at
//! the middle of the world, and which of two that are too near each other goes is settled before
//! anything is asked about the ground. So water, a clearing or a wall takes plants away and never
//! moves one.

use std::sync::Arc;

use thrum_core::profile::{StateDecodeError, StateEncode};
use thrum_sim3d::{MeshPlacement, MeshSource, Piece, PieceBuilder, SourceError, Vector3};

use super::{Feel, Flooded, GroundPoint, Level3d, LevelMut3d, Recipe, Solid, Terrain, shapes};
use crate::{
    Angle, Data, Error, Layer, LevelPiece, Model, Num, Result, SolidLayer, Transform3d, Vec3,
    data::{DataReader, DataWriter, schema_hash, schema_id},
    frame::{model, particle::mix64},
    num,
    space3d::point,
    vec3,
};

/// The most plants one planting has.
pub(super) const MOST: usize = 20_000;
/// The most squares of the lattice that are looked at for one planting.
const SQUARES: usize = 200_000;
/// The most clearings one planting keeps, and the most pieces it keeps off.
const CLEARINGS: usize = 4_096;
/// The most shapes that are added to one plant.
const SHAPES: usize = 16;
/// Of the squares of the lattice, how many hold a plant on open ground, and a little over.
const SHARE: Num = num(0.46);
/// How far a plant stands from water, and from the side of a solid piece, in metres.
const BANK: Num = Num::ONE;
const BESIDE: Num = num(0.5);
/// The tangent of the steepest slope that plants stand on, 30 degrees, squared.
const STEEP: Num = num(1.0 / 3.0);
/// The smallest and the largest a plant is beside its model.
const SIZES: [Num; 2] = [num(0.78), num(1.24)];
/// Sides of a trunk that something can walk into.
const SIDES: usize = 8;

/// One plant to [scatter](LevelMut3d::plant) over a level's [`Terrain`]: a tree, a bush or a stone.
///
/// They vary in size and in the way they face. They stay out of water and a metre from it, off slopes
/// over 30 degrees, and off every solid piece that stands when they are planted. Those of a second
/// planting stand in the gaps of the first.
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn grow(mut level: LevelMut3d) {
///     level.load(&Terrain::flat(256), GROUND);
///     let pine = Model::cone(1.6, 7).standing().material(Color::hex(0x2f5d3a));
///     level.plant(Plants::of(pine).apart(7).solid(0.3, GROUND).keep_clear((0, 30), 12));
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Plants {
    pub(super) model: Model,
    /// The shapes that were added to it, by where each is on the plant.
    more: Arc<[(Model, Transform3d)]>,
    apart: Num,
    trunk: Option<(Num, Layer)>,
    /// What a trunk is to a body, until the piece they are planted as says it.
    feel: Feel,
    seed: u64,
    clear: Arc<[(GroundPoint, Num)]>,
    /// What stood when they were planted.
    off: Arc<[Footprint]>,
}

impl Plants {
    /// Plants that look like this model, 6 m apart. A shape stands on its foot, and a model of a file
    /// on its own origin unless it is [`standing`](Model::standing).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const PINE: ModelAsset = ModelAsset::new("pine", [-2.0, 0.0, -2.0], [2.0, 9.0, 2.0]);
    /// let _pines = Plants::of(Model::new(PINE));
    /// ```
    pub fn of(model: Model) -> Self {
        let shape = !matches!(model.solid, model::Solid::Asset(_));
        Self {
            model: if shape { model.standing() } else { model },
            more: Arc::default(),
            apart: Num::from(6),
            trunk: None,
            feel: Feel::default(),
            seed: 0,
            clear: Arc::default(),
            off: Arc::default(),
        }
    }

    /// Add another shape to each, such as a crown to a trunk. Its place is measured from the plant's foot.
    /// A model of a file holds all of its own parts and takes no more.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let trunk = Model::cylinder(0.5, 3).material(Color::hex(0x5b4330));
    /// let crown = Model::sphere(2).material(Color::hex(0x3f6b2f));
    /// let _oaks = Plants::of(trunk).with(crown, vec3(0, 4, 0)).apart(9);
    /// ```
    #[must_use]
    pub fn with(mut self, shape: Model, at: impl Into<Transform3d>) -> Self {
        let next = (shape, at.into());
        self.more = self.more.iter().copied().chain([next]).collect();
        self
    }

    /// The least distance between two of them, in metres, 6 unless said.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _thicket = Plants::of(Model::sphere(0.8)).apart(2);
    /// ```
    #[must_use]
    pub fn apart(mut self, metres: impl Into<Num>) -> Self {
        self.apart = metres.into();
        self
    }

    /// Leave none within so many metres of a place. Say it again for each clearing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _wood = Plants::of(Model::cone(1.6, 7)).keep_clear((0, 30), 12).keep_clear((40, 0), 8);
    /// ```
    #[must_use]
    pub fn keep_clear(mut self, place: impl Into<GroundPoint>, radius: impl Into<Num>) -> Self {
        let next = (place.into(), radius.into());
        self.clear = self.clear.iter().copied().chain([next]).collect();
        self
    }

    /// Give each an upright trunk, so thick from its middle to its side, that stops moves and rays on
    /// a layer. A larger plant has a thicker one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const TREES: Layer = Layer::new("trees");
    /// let _wood = Plants::of(Model::cone(1.6, 7)).solid(0.3, TREES);
    /// ```
    #[must_use]
    pub fn solid(mut self, radius: impl Into<Num>, layer: impl Into<SolidLayer>) -> Self {
        let SolidLayer { layer, feel } = layer.into();
        (self.trunk, self.feel) = (Some((radius.into(), layer)), feel);
        self
    }

    /// Scatter them another way, 0 unless said.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _birches = Plants::of(Model::cone(1.2, 9)).seed(7);
    /// ```
    #[must_use]
    pub const fn seed(mut self, number: u64) -> Self {
        self.seed = number;
        self
    }

    pub(super) fn layer(&self) -> Option<Layer> {
        self.trunk.map(|(_, layer)| layer)
    }

    /// Why these cannot be planted, naming the argument at fault, and what to do.
    fn fault(&self) -> Option<(String, &'static str)> {
        const SIZE: &str =
            "Use sizes over 0 m and places within 32,768 m of the origin on each axis.";
        let sized = |fault: String| (fault, SIZE);
        let bound = Num::from(thrum_sim3d::DOMAIN_BOUND);
        let size = |name: &str, metres: Num| {
            (!metres.0.is_finite() || metres <= 0 || metres > bound)
                .then(|| format!("{name}: {} m is not a size", metres.float()))
        };
        if shapes::Placed::new(&self.model, Transform3d::ORIGIN)
            .fault()
            .is_some()
        {
            return Some(sized("the model has no size".to_owned()));
        }
        for (shape, at) in self.more.iter() {
            let file = |model: &Model| matches!(model.solid, model::Solid::Asset(_));
            if file(&self.model) || file(shape) {
                return Some((
                    "with: only a shape is added to a shape, and a model of a file is whole".into(),
                    "Put every part of the plant in its file, or make all of it of shapes.",
                ));
            }
            if shapes::Placed::new(shape, *at).fault().is_some() {
                return Some(sized("with: the shape has no size or no place".to_owned()));
            }
        }
        if self.more.len() > SHAPES {
            return Some((
                format!("with: a plant has at most {SHAPES} more shapes"),
                "Make it of fewer shapes, or as one model in a file.",
            ));
        }
        if self.clear.len().max(self.off.len()) > CLEARINGS {
            return Some((
                format!("they keep off more than {CLEARINGS} clearings or solid pieces"),
                "Clear wider circles, or plant before the smallest pieces are added.",
            ));
        }
        size("apart", self.apart)
            .or_else(|| self.trunk.and_then(|(radius, _)| size("solid", radius)))
            .or_else(|| {
                self.clear
                    .iter()
                    .find_map(|(_, radius)| size("keep_clear", *radius))
            })
            .or_else(|| {
                let known = |at: Num| at.0.is_finite() && at.abs() <= bound;
                self.clear
                    .iter()
                    .any(|(at, _)| !(known(at.x) && known(at.z)))
                    .then(|| "keep_clear: a place is not in the world".to_owned())
            })
            .map(sized)
    }

    /// These, keeping off what stands in a level now.
    fn keeping_off(mut self, level: &Recipe) -> Self {
        self.off = level
            .pieces
            .iter()
            .filter_map(|piece| Footprint::of(&piece.solid))
            .collect();
        self
    }

    /// What the places come from, and not what they look like: another colour, another crown or a file
    /// that was drawn anew grows the same wood.
    fn salt(&self) -> u64 {
        let mut digest = thrum_core::profile::Digest::default();
        let writer = &mut DataWriter::new(&mut digest);
        match self.model.solid {
            model::Solid::Asset(asset) => {
                let name = asset.name.id;
                name.write(writer);
                // Its own size is the file's. One that the rule gives tells two plantings of it apart.
                if self.model.size != asset.size() {
                    (self.model.size.y * 100).round().write(writer);
                }
            }
            solid => {
                solid.write(writer);
                self.model.size.write(writer);
            }
        }
        self.apart.write(writer);
        self.seed.write(writer);
        let hash = digest.finish();
        let bytes = hash.to_le_bytes();
        u64::from_le_bytes(std::array::from_fn(|index| bytes[index]))
    }

    pub(super) fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.model.write(writer);
        (self.more.len() as u64).write(writer);
        for (shape, at) in self.more.iter() {
            shape.write(writer);
            at.write(writer);
        }
        self.apart.write(writer);
        self.trunk.write(writer);
        self.seed.write(writer);
        (self.clear.len() as u64).write(writer);
        for (at, radius) in self.clear.iter() {
            [at.x, at.z, *radius].write(writer);
        }
        (self.off.len() as u64).write(writer);
        for footprint in self.off.iter() {
            [footprint.at, footprint.along, footprint.half].write(writer);
        }
    }

    pub(super) fn read(
        input: &mut DataReader<'_, '_>,
    ) -> std::result::Result<Self, StateDecodeError> {
        fn value<T: Data>(
            input: &mut DataReader<'_, '_>,
        ) -> std::result::Result<T, StateDecodeError> {
            T::read(input).map_err(|_| StateDecodeError::Invalid)
        }
        let count = |input: &mut DataReader<'_, '_>, most: usize| {
            usize::try_from(value::<u64>(input)?)
                .ok()
                .filter(|count| *count <= most)
                .ok_or(StateDecodeError::Limit)
        };
        let model = value(input)?;
        let more = (0..count(input, SHAPES)?)
            .map(|_| Ok((value(input)?, value(input)?)))
            .collect::<std::result::Result<_, _>>()?;
        let apart = value(input)?;
        let (trunk, seed) = (value(input)?, value(input)?);
        let clear = (0..count(input, CLEARINGS)?)
            .map(|_| value(input).map(|[x, z, radius]: [Num; 3]| (GroundPoint { x, z }, radius)))
            .collect::<std::result::Result<_, _>>()?;
        let off = (0..count(input, CLEARINGS)?)
            .map(|_| {
                value(input).map(|[at, along, half]: [[Num; 2]; 3]| Footprint { at, along, half })
            })
            .collect::<std::result::Result<_, _>>()?;
        let plants = Self {
            model,
            more,
            apart,
            trunk,
            feel: Feel::default(),
            seed,
            clear,
            off,
        };
        if plants.fault().is_some() {
            return Err(StateDecodeError::Invalid);
        }
        Ok(plants)
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> serde_json::Value {
        let clear = self.clear.iter().map(|(at, radius)| {
            serde_json::json!({"at": [at.x.float(), at.z.float()], "radius": radius.float()})
        });
        serde_json::json!({
            "plant": self.model.dev_read(),
            "with": self.more.iter().map(|(shape, _)| shape.dev_read()).collect::<Vec<_>>(),
            "apart": self.apart.float(),
            "solid": self.trunk.map(|(radius, layer)| {
                serde_json::json!({"radius": radius.float(), "layer": layer.dev_read()})
            }),
            "seed": self.seed,
            "keep_clear": clear.collect::<Vec<_>>(),
        })
    }
}

/// The ground under a solid piece, as a rectangle that is turned as the piece is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Footprint {
    at: [Num; 2],
    /// Which way its first side runs.
    along: [Num; 2],
    /// Half of either side.
    half: [Num; 2],
}

impl Footprint {
    fn of(solid: &Solid) -> Option<Self> {
        match solid {
            Solid::Box(centre, size, _) => Some(Self {
                at: [centre.x, centre.z],
                along: [Num::ONE, Num::ZERO],
                half: [size.x / 2, size.z / 2],
            }),
            Solid::Model(model, pose, Some(_)) => {
                let (middle, sides) = shapes::Placed::new(model, *pose).reach();
                // Along its longest level side.
                let level = |side: Vec3| side.x * side.x + side.z * side.z;
                let longest = sides
                    .into_iter()
                    .reduce(|a, b| if level(b) > level(a) { b } else { a })
                    .unwrap_or(Vec3::X);
                let along = vec3(longest.x, 0, longest.z).normalized_or_zero();
                let along = if along == Vec3::ZERO { Vec3::X } else { along };
                let half = |x: Num, z: Num| {
                    sides
                        .iter()
                        .map(|side| (side.x * x + side.z * z).abs())
                        .sum()
                };
                Some(Self {
                    at: [middle.x, middle.z],
                    along: [along.x, along.z],
                    half: [half(along.x, along.z), half(-along.z, along.x)],
                })
            }
            _ => None,
        }
    }

    /// Half the sides of the upright square that holds it and so much round it.
    fn reach(&self, more: Num) -> Num {
        let [a, b] = self.half.map(|half| half + more);
        (a * a + b * b).sqrt()
    }

    fn holds(&self, [x, z]: [Num; 2], more: Num) -> bool {
        let [dx, dz] = [x - self.at[0], z - self.at[1]];
        let along = dx * self.along[0] + dz * self.along[1];
        let across = dz * self.along[0] - dx * self.along[1];
        along.abs() <= self.half[0] + more && across.abs() <= self.half[1] + more
    }
}

/// Why plants that had a place do not stand there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Dropped {
    pub(crate) water: u32,
    pub(crate) steep: u32,
    pub(crate) cleared: u32,
    pub(crate) pieces: u32,
    pub(crate) plants: u32,
}

/// The plants of one planting where they stand.
pub(crate) struct Wood {
    /// What they were worked out from: the ground, and the planting.
    ground: Terrain,
    water: Option<u128>,
    /// The plantings that these give way to.
    before: Vec<u128>,
    plants: Plants,
    places: Vec<Transform3d>,
    #[cfg_attr(not(feature = "dev"), expect(dead_code, reason = "a tool tells it"))]
    dropped: Dropped,
    /// The place in each square, if there is one, to find the trunk at a point.
    lattice: Lattice,
    /// The name of all that.
    key: u128,
}

impl std::fmt::Debug for Wood {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Wood({:x}, {} plants)", self.key, self.places.len())
    }
}

/// The squares that the terrain lies in, and what stands in each.
#[derive(Default)]
struct Lattice {
    side: Num,
    first: [i32; 2],
    size: [usize; 2],
    held: Vec<u32>,
}

impl Lattice {
    const NONE: u32 = u32::MAX;

    /// The squares over a stretch of the world, or how many there would be if they are too many.
    fn over(low: [Num; 2], high: [Num; 2], side: Num) -> std::result::Result<Self, Num> {
        let first = low.map(|at| (at / side).floor() - 1);
        let last = high.map(|at| (at / side).floor() + 1);
        let count = [0, 1].map(|axis| last[axis] - first[axis] + 1);
        if count[0] * count[1] > Num::from(SQUARES) {
            return Err(count[0] * count[1]);
        }
        let size = count.map(|count| usize::try_from(count.to_i32()).unwrap_or(0));
        Ok(Self {
            side,
            first: first.map(Num::to_i32),
            size,
            held: vec![Self::NONE; size[0] * size[1]],
        })
    }

    fn square(&self, slot: usize) -> [i32; 2] {
        let at = [slot % self.size[0], slot / self.size[0]];
        let [x, z] = at.map(|at| i32::try_from(at).unwrap_or(0));
        [self.first[0] + x, self.first[1] + z]
    }

    /// Every slot within so many metres of a point along either axis.
    fn near(&self, at: [Num; 2], reach: Num) -> impl Iterator<Item = usize> + use<> {
        let [width, depth] = self.size;
        let range = |axis: usize| {
            let from = Num::from(self.first[axis]);
            let most = Num::from(self.size[axis]);
            let square = |at: Num| ((at / self.side).floor() - from).clamp(-1, most).to_i32();
            let (low, high) = (square(at[axis] - reach), square(at[axis] + reach) + 1);
            let whole = |at: i32| usize::try_from(at.max(0)).unwrap_or(0);
            whole(low)..whole(high).min([width, depth][axis])
        };
        let (columns, rows) = (range(0), range(1));
        rows.flat_map(move |row| columns.clone().map(move |column| row * width + column))
    }
}

/// A number of 64 bits from a square of the lattice. Each of its parts is as good as the whole.
fn hash(salt: u64, [x, z]: [i32; 2]) -> u64 {
    let whole = |at: i32| u64::from(at.cast_unsigned());
    mix64(salt ^ mix64(whole(x) | whole(z) << 32))
}

/// A share from none to one, from one of the four parts of a hash.
fn share(hash: u64, part: u32) -> Num {
    Num::from((hash >> (16 * part)) & 0xffff) / 65_536
}

impl Wood {
    /// Where plants stand on this ground, among those of the plantings before them.
    fn of(
        plants: &Plants,
        ground: &Terrain,
        water: Option<&Flooded>,
        before: &[(usize, Arc<Self>)],
    ) -> Result<Self> {
        let too_many = |plants: String, least: Num| {
            // To a tenth of a metre, and never the one that failed.
            let least = (least * 10).ceil() / 10;
            Err(Error::refused(
                "T0622",
                "level plants",
                format!("{plants}, where a planting has at most {MOST}"),
                format!(
                    "Plant them further apart: .apart({}) fits. Or plant on a smaller terrain.",
                    least.float()
                ),
            ))
        };
        let apart = plants.apart;
        let low = ground.origin();
        let across = [low.x * -2, low.z * -2];
        let least = (across[0] * across[1] * SHARE / MOST).sqrt();
        let lattice = Lattice::over([low.x, low.z], [-low.x, -low.z], apart);
        let mut lattice = match lattice {
            Ok(lattice) => lattice,
            Err(squares) => {
                let many = (squares * SHARE).float();
                return too_many(format!("there is room for some {many:.0} of them"), least);
            }
        };
        let salt = plants.salt();
        let candidates = standing(&lattice, salt);
        let blocked = blocked(plants, &lattice, &candidates);
        let (mut places, mut dropped) = (Vec::new(), Dropped::default());
        for (slot, at) in candidates.iter().enumerate() {
            let Some([x, z]) = *at else { continue };
            let Some(height) = ground.surface(vec3(x, 0, z)) else {
                continue;
            };
            let slope = slope(ground, [x, z], height);
            let count = if blocked[slot] == CLEARED {
                &mut dropped.cleared
            } else if blocked[slot] == PIECE {
                &mut dropped.pieces
            } else if before.iter().any(|(_, wood)| wood.crowds([x, z], apart)) {
                &mut dropped.plants
            } else if water.is_some_and(|water| wet(water, [x, z])) {
                &mut dropped.water
            } else if slope > STEEP {
                &mut dropped.steep
            } else {
                let hash = hash(!salt, lattice.square(slot));
                let scale = SIZES[0].lerp(SIZES[1], share(hash, 0));
                // The low side of its foot is in the ground too.
                let sunk = plants.foot() * scale * slope.sqrt();
                lattice.held[slot] = u32::try_from(places.len()).unwrap_or(Lattice::NONE);
                places.push(
                    Transform3d::at(x, height - sunk, z)
                        .turned_y(Angle::turns(share(hash, 1)))
                        .scaled(scale),
                );
                continue;
            };
            *count += 1;
        }
        if places.len() > MOST {
            let least = apart * (Num::from(places.len()) / MOST).sqrt() * num(1.02);
            return too_many(format!("there are {} of them", places.len()), least);
        }
        let mut digest = thrum_core::profile::Digest::default();
        plants.write(&mut DataWriter::new(&mut digest));
        let water = water.map(Flooded::id);
        let key = water.unwrap_or_else(|| schema_id("thrum::Plants", &[]));
        let before = keys(before);
        let key = before
            .iter()
            .fold(key, |key, before| schema_hash(key, &before.to_le_bytes()));
        Ok(Self {
            key: schema_hash(key, &digest.finish().to_le_bytes()),
            before,
            ground: ground.clone(),
            water,
            plants: plants.clone(),
            places,
            dropped,
            lattice,
        })
    }

    /// Whether these are such plants on this ground.
    fn is(
        &self,
        plants: &Plants,
        ground: &Terrain,
        water: Option<&Flooded>,
        before: &[u128],
    ) -> bool {
        self.plants == *plants
            && self.before == before
            && self.water == water.map(Flooded::id)
            && self.ground.same_shape(ground)
    }

    /// Whether a plant of another planting would stand too near one of these: half as far as either
    /// keeps from its own.
    fn crowds(&self, [x, z]: [Num; 2], apart: Num) -> bool {
        let reach = (self.plants.apart + apart) / 4;
        self.lattice
            .near([x, z], reach)
            .filter_map(|slot| self.places.get(self.lattice.held[slot] as usize))
            .any(|place| {
                let [dx, dz] = [x - place.position.x, z - place.position.z];
                dx * dx + dz * dz < reach * reach
            })
    }

    pub(crate) const fn key(&self) -> u128 {
        self.key
    }

    /// Half of that name, for what has only so much room.
    #[expect(clippy::cast_possible_truncation, reason = "half of a hash is a hash")]
    pub(super) const fn low_key(&self) -> u64 {
        self.key as u64
    }

    /// What each of them looks like.
    pub(crate) const fn model(&self) -> &Model {
        &self.plants.model
    }

    /// The shapes that it has besides, and where on the plant.
    #[cfg(feature = "outdoors")]
    pub(crate) fn more(&self) -> &[(Model, Transform3d)] {
        &self.plants.more
    }

    /// Where each of them stands, how it is turned and its size beside its model's.
    pub(crate) fn places(&self) -> &[Transform3d] {
        &self.places
    }

    pub(super) fn into_places(self) -> Vec<Transform3d> {
        self.places
    }

    /// What was planted, how many stand and why the rest do not.
    #[cfg(feature = "dev")]
    pub(super) fn report(&self) -> serde_json::Value {
        let mut report = self.plants.dev_read();
        let Dropped {
            water,
            steep,
            cleared,
            pieces,
            plants,
        } = self.dropped;
        report["stand"] = self.places.len().into();
        report["dropped"] = serde_json::json!({
            "in or beside water": water, "on a steep slope": steep, "in a clearing": cleared,
            "too near a solid piece": pieces, "too near another planting": plants,
        });
        report
    }

    /// The trunks as collision, upright, as tall as the plants and closed at the top, for a low one may
    /// be stood on. Nothing gets to one from below.
    pub(super) fn trunks(&self, layer: u8) -> std::result::Result<Piece, SourceError> {
        let radius = self.plants.trunk.map_or(Num::ONE, |(radius, _)| radius);
        let mut corners = Vec::with_capacity(self.places.len() * SIDES * 2);
        let mut triangles = Vec::with_capacity(self.places.len() * (SIDES * 3 - 2));
        for place in &self.places {
            let first = u32::try_from(corners.len()).map_err(|_| SourceError::Layout)?;
            let (radius, tall) = (radius * place.scale, self.plants.tall() * place.scale);
            for side in 0..SIDES {
                let turn = Angle::turns(Num::from(side) / SIDES).direction();
                let foot = place.position + vec3(turn.x * radius, 0, turn.y * radius);
                corners.push(point(foot));
                corners.push(point(foot + Vec3::UP * tall));
            }
            let sides = u32::try_from(SIDES).unwrap_or(0);
            for side in 0..sides {
                let [here, next] = [side, (side + 1) % sides].map(|side| first + side * 2);
                triangles.push([here, here + 1, next]);
                triangles.push([next, here + 1, next + 1]);
            }
            let top = |side: u32| first + side * 2 + 1;
            triangles.extend((1..sides - 1).map(|side| [top(0), top(side + 1), top(side)]));
        }
        let placement = MeshPlacement {
            origin: Vector3::ZERO,
            axes: Vector3::AXES,
        };
        PieceBuilder::default().mesh(layer, &MeshSource::new(corners, triangles)?, placement)
    }

    /// Whether a point is inside a trunk, whose triangles say only where its sides are.
    pub(super) fn holds(&self, at: Vec3) -> bool {
        let Some((radius, _)) = self.plants.trunk else {
            return false;
        };
        self.lattice
            .near([at.x, at.z], radius * SIZES[1])
            .filter_map(|slot| self.places.get(self.lattice.held[slot] as usize))
            .any(|place| {
                let [dx, dy, dz] = [
                    at.x - place.position.x,
                    at.y - place.position.y,
                    at.z - place.position.z,
                ];
                let radius = radius * place.scale;
                dx * dx + dz * dz <= radius * radius
                    && dy >= 0
                    && dy <= self.plants.tall() * place.scale
            })
    }
}

impl Plants {
    /// How high it reaches over its foot.
    fn tall(&self) -> Num {
        let top = |(shape, at): &(Model, Transform3d)| {
            let (middle, sides) = shapes::Placed::new(shape, *at).reach();
            middle.y + sides.iter().map(|side| side.y.abs()).sum::<Num>()
        };
        self.more.iter().map(top).fold(self.model.size.y, Num::max)
    }

    /// How far a plant's foot reaches from its middle: its trunk's side, or a part of a shape's.
    fn foot(&self) -> Num {
        let Vec3 { x, y, z } = self.model.size;
        match (self.trunk, self.model.solid) {
            (Some((radius, _)), _) => radius,
            (None, model::Solid::Asset(_)) => y / 50,
            (None, _) => x.min(z) / 4,
        }
    }
}

/// Where a plant would stand in each square if the ground did not matter. Of two that are too near
/// each other, the one that comes later by its hash gives way.
fn standing(lattice: &Lattice, salt: u64) -> Vec<Option<[Num; 2]>> {
    let mut order: Vec<_> = (0..lattice.held.len())
        .map(|slot| (hash(salt, lattice.square(slot)), slot))
        .collect();
    order.sort_unstable();
    let mut stands: Vec<Option<[Num; 2]>> = vec![None; lattice.held.len()];
    let apart = lattice.side * lattice.side;
    for (hash, slot) in order {
        let square = lattice.square(slot).map(Num::from);
        let at =
            [(0, 0), (1, 1)].map(|(axis, part)| (square[axis] + share(hash, part)) * lattice.side);
        let near = |other: usize| {
            stands[other].is_some_and(|[x, z]| {
                let [dx, dz] = [x - at[0], z - at[1]];
                dx * dx + dz * dz < apart
            })
        };
        if !lattice.near(at, lattice.side).any(near) {
            stands[slot] = Some(at);
        }
    }
    stands
}

const CLEARED: u8 = 1;
const PIECE: u8 = 2;

/// The squares whose plant a clearing or a solid piece takes away.
fn blocked(plants: &Plants, lattice: &Lattice, stands: &[Option<[Num; 2]>]) -> Vec<u8> {
    let mut blocked = vec![0; stands.len()];
    let trunk = plants
        .trunk
        .map_or(Num::ZERO, |(radius, _)| radius * SIZES[1]);
    let more = BESIDE + trunk;
    for footprint in plants.off.iter() {
        for slot in lattice.near(footprint.at, footprint.reach(more)) {
            if stands[slot].is_some_and(|at| footprint.holds(at, more)) {
                blocked[slot] = PIECE;
            }
        }
    }
    for (middle, radius) in plants.clear.iter() {
        for slot in lattice.near([middle.x, middle.z], *radius) {
            let inside = |[x, z]: [Num; 2]| {
                let [dx, dz] = [x - middle.x, z - middle.z];
                dx * dx + dz * dz <= *radius * *radius
            };
            if stands[slot].is_some_and(inside) {
                blocked[slot] = CLEARED;
            }
        }
    }
    blocked
}

/// How steep the ground is about a point: the tangent of its slope, squared.
fn slope(ground: &Terrain, [x, z]: [Num; 2], height: Num) -> Num {
    let step = ground.cell().max(Num::ONE);
    // Past an edge, the edge goes on.
    let at = |dx: Num, dz: Num| ground.surface(vec3(x + dx, 0, z + dz)).unwrap_or(height);
    let rise = |a: Num, b: Num| (b - a) / (step * 2);
    let [dx, dz] = [
        rise(at(-step, Num::ZERO), at(step, Num::ZERO)),
        rise(at(Num::ZERO, -step), at(Num::ZERO, step)),
    ];
    dx * dx + dz * dz
}

/// Whether a point is in water or on its bank.
fn wet(water: &Flooded, [x, z]: [Num; 2]) -> bool {
    water.water([x, z]).is_some()
        || (0..8).any(|side| {
            let turn = Angle::turns(Num::from(side) / 8).direction() * BANK;
            water.water([x + turn.x, z + turn.y]).is_some()
        })
}

fn keys(woods: &[(usize, Arc<Wood>)]) -> Vec<u128> {
    woods.iter().map(|(_, wood)| wood.key).collect()
}

fn no_ground() -> Error {
    Error::refused(
        "T0622",
        "level plants",
        "the level has no terrain for its plants to stand on",
        "Give the scene one: scene.ground(Terrain::flat(128).on(GROUND)).",
    )
}

/// The woods of a recipe on its ground, by the place of each planting in the recipe. Those that stand
/// as they did are taken from an earlier build.
pub(super) fn woods(
    recipe: &Recipe,
    ground: Option<&Terrain>,
    water: Option<&Flooded>,
    earlier: &[(usize, Arc<Wood>)],
) -> Result<Vec<(usize, Arc<Wood>)>> {
    let plantings = recipe
        .pieces
        .iter()
        .enumerate()
        .filter_map(|(entry, piece)| match &piece.solid {
            Solid::Plants(plants) => Some((entry, plants)),
            _ => None,
        });
    let mut woods: Vec<(usize, Arc<Wood>)> = Vec::new();
    for (entry, plants) in plantings {
        let ground = ground.ok_or_else(no_ground)?;
        ground.check()?;
        let before = keys(&woods);
        let known = |(_, wood): &&(usize, Arc<Wood>)| wood.is(plants, ground, water, &before);
        let wood = match earlier.iter().find(known) {
            Some((_, wood)) => Arc::clone(wood),
            None => Arc::new(Wood::of(plants, ground, water, &woods)?),
        };
        woods.push((entry, wood));
    }
    Ok(woods)
}

impl Level3d<'_> {
    /// Where such plants would stand if they were planted now, each turned and sized as it would be.
    /// Nothing is planted: spawn a tree at each, and a rule can fell it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)]
    /// struct Tree { wood: u8 }
    /// fn pine() -> Model { Model::cone(1.6, 7).standing().material(Color::hex(0x2f5d3a)) }
    /// fn fellable(level: Level3d, mut entities: Entities) {
    ///     for place in level.scatter(Plants::of(pine()).apart(12)) {
    ///         entities.spawn((place, pine(), Tree { wood: 3 }));
    ///     }
    /// }
    /// ```
    pub fn scatter(&self, plants: Plants) -> impl Iterator<Item = Transform3d> + use<> {
        let plants = plants.keeping_off(self.recipe);
        let places = || {
            if let Some((fault, fix)) = plants.fault() {
                return Err(super::refused_with("plants", fault, fix));
            }
            let ground = self.built.ground(self.recipe).ok_or_else(no_ground)?;
            Wood::of(
                &plants,
                ground,
                self.built.flooded.as_deref(),
                &self.built.woods,
            )
        };
        let places = match places() {
            Ok(wood) => wood.into_places(),
            Err(error) => {
                self.refuse(error);
                Vec::new()
            }
        };
        places.into_iter()
    }
}

impl LevelMut3d<'_> {
    /// Scatter plants over the terrain, all as one piece. They keep off every other solid piece that
    /// stands by now, so plant after the cabin. Nothing added or removed later moves one, but water
    /// poured over them takes them away. A level needs a [`Terrain`] for them to stand on.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn grow(mut level: LevelMut3d) {
    ///     let pine = Model::cone(1.6, 7).standing().material(Color::hex(0x2f5d3a));
    ///     level.plant(Plants::of(pine).apart(7).solid(0.3, GROUND));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn plant(&mut self, plants: Plants) -> LevelPiece {
        let mut plants = plants.keeping_off(self.recipe());
        let feel = std::mem::take(&mut plants.feel);
        if let Some((fault, fix)) = plants.fault() {
            self.refuse(super::refused_with("plants", fault, fix));
            return LevelPiece(0);
        }
        self.push(Solid::Plants(plants), feel)
    }
}
