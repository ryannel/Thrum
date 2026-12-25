use std::{
    borrow::Cow,
    collections::HashSet,
    fmt,
    sync::{Arc, OnceLock},
};

use thrum_core::profile::{Number, StateEncode};
use thrum_land::{Heights, Land, TILE_CELLS};
use thrum_sim3d::{HeightTiles, Heightfield, SourceError};

use super::soil::{Soil, SoilAsset, name};
use crate::{
    Error, Ground, Material, Num, Result, SolidLayer, Vec3,
    content::{ContentField, ContentInput, ContentShape},
    data::schema_hash,
    vec3,
};

/// The ground of a 3D scene: a grid of heights, and the soils that lie on it. What is drawn and
/// what is stood on both come from it.
///
/// [`Self::shaped`] makes hills from a function, and [`Scene::ground`](crate::Scene::ground) takes
/// them. [`Self::from_heights`] takes a small grid, which a rule may also put in a level with
/// [`LevelMut3d::load`](crate::LevelMut3d::load). A record holds such a grid as
/// `(cell: 1.0, heights: [[0.0, 0.0], [0.5, 1.0]])`.
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// #[derive(Content)]
/// struct Valley { terrain: Terrain }
/// fn enter(valleys: Content<Valley>, mut level: LevelMut3d) {
///     for (_, valley) in valleys.iter() { level.load(&valley.terrain, GROUND); }
/// }
/// ```
#[derive(Clone)]
pub struct Terrain {
    grid: Arc<Grid>,
    /// The first lies everywhere.
    #[expect(
        clippy::rc_buffer,
        reason = "a soil is added to the list that nobody else has"
    )]
    soils: Arc<Vec<Soil>>,
    /// The ground made of both, once somebody asks. Every clone shares its tiles.
    land: Arc<OnceLock<Arc<Land>>>,
    /// Where a shore's soil lies, once water has been poured over this ground.
    shore: Option<Arc<thrum_land::Map>>,
}

struct Grid {
    /// Hash of the grid. Two terrains of the same heights are one ground, whatever lies on it.
    id: OnceLock<u128>,
    cell: Num,
    width: usize,
    depth: usize,
    heights: Shape,
    fault: Option<Fault>,
}

enum Shape {
    Heights(Arc<[Number]>),
    Function(fn(Num, Num) -> Num),
}

/// Why no level can stand on a grid.
enum Fault {
    /// A field of a grid of heights.
    Field(String),
    /// How large the ground is, and the nearest size it may have in metres.
    Size(String, Num),
}

/// The heights of a land from a function, as collision reads them.
struct Tiles(Arc<Land>);

impl HeightTiles for Tiles {
    fn heights(&self, x: i32, z: i32) -> &[Number] {
        self.0.tile(x, z).heights()
    }

    fn range(&self, x: i32, z: i32) -> [Number; 2] {
        self.0.tile(x, z).range()
    }
}

/// Higher than ground is seen to go, in metres, up or down.
const HIGHEST: f32 = 4_000.0;
/// Cells along a side a function's ground may have.
const LARGEST: i32 = 2_048;
/// How far a function's ground may reach from the middle of the world.
const FARTHEST: i32 = 8_192;
/// Soils a ground may have.
const SOILS: usize = 128;
/// Soils with pictures of their own a ground may have. Each takes 11 MB of the device.
const PICTURED: usize = 32;

impl Terrain {
    /// Make a terrain from rows of heights in metres, `cell` metres apart, centred on the origin.
    ///
    /// Heights in a row run east, along +X, and the rows run south, along +Z, so the rows read
    /// as a map with north at the top. A grid no level can stand on, such as one with rows of
    /// different lengths, is refused when it is loaded.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// // A hill 2 m high in the middle of a square 4 m across.
    /// let _hill = Terrain::from_heights([[0, 0, 0], [0, 2, 0], [0, 0, 0]], 2);
    /// ```
    pub fn from_heights<R>(rows: impl IntoIterator<Item = R>, cell: impl Into<Num>) -> Self
    where
        R: IntoIterator<Item: Into<Num>>,
    {
        let cell = cell.into();
        let mut heights = Vec::<Num>::new();
        let (mut width, mut depth) = (0, 0);
        let mut fault = None;
        for row in rows {
            let first = heights.len();
            heights.extend(row.into_iter().map(Into::into));
            let count = heights.len() - first;
            if depth == 0 {
                width = count;
            } else if count != width && fault.is_none() {
                fault = Some(format!(
                    "heights: row {depth} has {count} where row 0 has {width}"
                ));
            }
            if fault.is_none()
                && let Some(at) = heights[first..]
                    .iter()
                    .position(|height| !height.0.is_finite())
            {
                fault = Some(format!("heights: row {depth}, height {at} is not finite"));
            }
            depth += 1;
        }
        if fault.is_none() && (width < 2 || depth < 2) {
            fault = Some(format!(
                "heights: {depth} rows of {width} make no ground, which takes two rows of two"
            ));
        }
        if fault.is_none() && !(cell.0.is_finite() && cell > 0) {
            fault = Some(format!("cell: {} is not a distance", cell.float()));
        }
        let heights = heights.into_iter().map(|height| height.0).collect();
        Self::new(cell, width, depth, heights, fault.map(Fault::Field))
    }

    /// Ground `across` metres on each side with its middle at the origin, whose height at a point is
    /// what `height` gives for its x and z. It has a height every `cell` metres.
    ///
    /// `height` is asked only for ground that somebody is near or sees, and may be asked again. It
    /// must give the same answer to the same question, so it uses its arguments and constants and
    /// nothing else. There are up to 2,048 cells on a side, in a multiple of 64.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// const LAND: Noise = Noise::new(44);
    /// fn height(x: Num, z: Num) -> Num { LAND.hills(x, z, 300) * 25 }
    /// fn country(scene: &mut Scene) {
    ///     let land = Terrain::shaped(1_024, 1, height)
    ///         .material(SoilAsset::GRASS)
    ///         .soil(Soil::new(SoilAsset::ROCK).steep(24, 34));
    ///     scene.ground(land.on(GROUND));
    /// }
    /// ```
    pub fn shaped(
        across: impl Into<Num>,
        cell: impl Into<Num>,
        height: fn(Num, Num) -> Num,
    ) -> Self {
        let (across, cell) = (across.into(), cell.into());
        let sound = across.0.is_finite() && cell.0.is_finite() && cell > 0 && across > 0;
        let (cells, fault) = if sound {
            let largest = Num::from(LARGEST).min(Num::from(2 * FARTHEST) / cell);
            let squares = (across / cell).min(largest) / Num::from(TILE_CELLS);
            let nearest = squares.round().max(Num::ONE) * Num::from(TILE_CELLS);
            let fault = (nearest * cell != across).then(|| {
                let [across, cell, side] = [across, cell, across / cell].map(Num::float);
                let size = format!("{across} m of {cell} m cells is {side} cells a side");
                Fault::Size(size, nearest * cell)
            });
            (nearest.0.to_i32(), fault)
        } else {
            let [across, cell] = [across, cell].map(Num::float);
            let size = format!("{across} m of {cell} m cells is no ground");
            (TILE_CELLS, Some(Fault::Size(size, Num::from(1_024))))
        };
        let side = usize::try_from(cells).unwrap_or(0) + 1;
        Self::of(Grid {
            id: OnceLock::new(),
            cell,
            width: side,
            depth: side,
            heights: Shape::Function(height),
            fault,
        })
    }

    /// Level ground so many metres across, at height zero, to dig a lake or to run a river in.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _meadow = Terrain::flat(128).material(Color::hex(0x6f8f4a));
    /// ```
    pub fn flat(across: impl Into<Num>) -> Self {
        let across = across.into();
        let cell = (across / 512).max(Num::ONE);
        let cells = (across / cell).round();
        if !(across > 0 && across <= 2 * FARTHEST) {
            let size = format!("{} m is no size for level ground", across.float());
            let fault = Some(Fault::Size(size, Num::from(1_024)));
            return Self::new(cell, 0, 0, Arc::default(), fault);
        }
        let side = usize::try_from(cells.to_i32()).unwrap_or(0).max(1) + 1;
        let heights = vec![Number::ZERO; side * side].into();
        Self::new(across / Num::from(side - 1), side, side, heights, None)
    }

    /// What a terrain is made of until it is given a material: the same as flat ground.
    pub(crate) fn plain() -> Material {
        Ground::plain()
    }

    fn new(
        cell: Num,
        width: usize,
        depth: usize,
        heights: Arc<[Number]>,
        fault: Option<Fault>,
    ) -> Self {
        Self::of(Grid {
            id: OnceLock::new(),
            cell,
            width,
            depth,
            heights: Shape::Heights(heights),
            fault,
        })
    }

    fn of(grid: Grid) -> Self {
        Self {
            grid: Arc::new(grid),
            soils: Arc::new(vec![Soil::new(Self::plain())]),
            land: Arc::default(),
            shore: None,
        }
    }

    /// This ground at other heights, as many as it has, and with water over it.
    pub(super) fn flooded(&self, heights: Arc<[Number]>, shore: thrum_land::Map) -> Self {
        let (width, depth) = self.size();
        Self {
            soils: Arc::clone(&self.soils),
            shore: Some(Arc::new(shore)),
            ..Self::new(self.cell(), width, depth, heights, None)
        }
    }

    fn laid(self, soils: impl FnOnce(&mut Vec<Soil>)) -> Self {
        let mut laid = self.soils;
        soils(Arc::make_mut(&mut laid));
        Self {
            grid: self.grid,
            soils: laid,
            // The tiles know their soils.
            land: Arc::default(),
            shore: self.shore,
        }
    }

    /// Say what the ground is made of: a soil, a colour or a [`Material`]. It lies wherever no
    /// later soil does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _sand = Terrain::from_heights([[0, 0], [0, 1]], 4).material(Color::hex(0xd8c08a));
    /// let _meadow = Terrain::from_heights([[0, 0], [0, 1]], 4).material(SoilAsset::GRASS);
    /// ```
    #[must_use]
    pub fn material(self, made_of: impl Into<SoilAsset>) -> Self {
        let made_of = made_of.into();
        self.laid(|soils| soils[0].made_of = made_of)
    }

    /// Lay a soil over the ones there are, wherever all that is asked of it is true.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn height(x: Num, z: Num) -> Num { x * z / 100 }
    /// let _hill = Terrain::shaped(256, 1, height)
    ///     .material(SoilAsset::GRASS)
    ///     .soil(Soil::new(SoilAsset::ROCK).steep(24, 34));
    /// ```
    #[must_use]
    pub fn soil(self, soil: Soil) -> Self {
        self.laid(|soils| soils.push(soil))
    }

    /// Lay a soil on every cliff: short for `.soil(Soil::new(made_of).steep(30, 42))`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _crag = Terrain::from_heights([[0, 0], [0, 9]], 4).steep(SoilAsset::ROCK);
    /// ```
    #[must_use]
    pub fn steep(self, made_of: impl Into<SoilAsset>) -> Self {
        self.soil(Soil::new(made_of).steep(30, 42))
    }

    /// Lay a soil beside the water that a rule [pours](crate::LevelMut3d::pour) over this ground, and
    /// under it. It lies nowhere until then.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _beach = Terrain::flat(128).material(SoilAsset::GRASS).shore(SoilAsset::SAND);
    /// ```
    #[must_use]
    pub fn shore(self, made_of: impl Into<SoilAsset>) -> Self {
        self.soil(Soil::beside_water(made_of))
    }

    /// Make this a scene's ground, solid on a layer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn height(x: Num, z: Num) -> Num { (x + z) / 10 }
    /// fn slope(scene: &mut Scene) {
    ///     scene.ground(Terrain::shaped(256, 1, height).on(GROUND));
    /// }
    /// ```
    #[must_use]
    pub fn on(self, layer: impl Into<SolidLayer>) -> Ground {
        Ground::from(self).on(layer)
    }

    /// The same heights with nothing on them.
    pub(super) fn bare(self) -> Self {
        self.laid(Vec::clear)
    }

    /// The one material that is all it is made of, or none for one with soils.
    pub(crate) fn whole(&self) -> Option<Material> {
        let [soil] = self.soils.as_slice() else {
            return None;
        };
        soil.plain()
    }

    /// The material of the soil that lies wherever no other does.
    #[cfg(feature = "play")]
    pub(crate) fn lowest(&self) -> Material {
        self.soils[0].made_of.material()
    }

    /// The colour of what lies wherever nothing else does.
    pub(crate) fn colour(&self) -> crate::Color {
        self.soils[0].made_of.colour()
    }

    /// How far its farthest corner is from an eye, as high as the world goes there.
    pub(crate) fn farthest(&self, eye: [f32; 3]) -> f32 {
        let [x, _, z] = self.origin().f32();
        let across = (eye[0].abs() - x).hypot(eye[2].abs() - z);
        across.hypot(HIGHEST + eye[1].abs()) + 1.0
    }

    /// Its soils, the lowest first.
    pub(crate) fn soils(&self) -> &[Soil] {
        &self.soils
    }

    /// The name of its soils.
    pub(crate) fn soils_name(&self) -> u64 {
        name(&self.soils)
    }

    /// A terrain of heights as [`thrum_land::to_bytes`] wrote them.
    pub(super) fn read(cell: Num, width: usize, heights: &[u8]) -> Option<Self> {
        let heights = thrum_land::from_bytes(heights)?;
        let sound = width >= 2 && heights.len() >= 2 * width && heights.len().is_multiple_of(width);
        let depth = heights.len() / width.max(1);
        (sound && cell.0.is_finite() && cell > 0)
            .then(|| Self::new(cell, width, depth, heights.into(), None))
    }

    /// Why no level can stand on this ground, naming the field at fault.
    pub(crate) fn check(&self) -> Result {
        match &self.grid.fault {
            Some(Fault::Field(fault)) => return Err(super::refused("terrain", fault.clone())),
            Some(Fault::Size(size, nearest)) => {
                return Err(Error::refused(
                    "T0631",
                    "Terrain::shaped",
                    format!(
                        "{size}, where a side has 64 to {LARGEST} in a multiple of 64 and reaches \
                         {FARTHEST} m from the middle"
                    ),
                    format!(
                        "Make it {} m across, or change the size of its cells.",
                        nearest.float()
                    ),
                ));
            }
            None => {}
        }
        if self.soils.len() > SOILS {
            let soils = format!("{} soils, where {SOILS} fit", self.soils.len());
            return Err(super::refused("terrain", soils));
        }
        let pictured: HashSet<_> = self.soils.iter().filter_map(Soil::pictures).collect();
        if pictured.len() > PICTURED {
            let soils = format!(
                "{} soils with pictures of their own, where a device holds {PICTURED}",
                pictured.len()
            );
            return Err(super::refused("terrain", soils));
        }
        match self.soils.iter().find_map(Soil::fault) {
            Some(fault) => Err(super::refused("soil", fault)),
            None => Ok(()),
        }
    }

    /// What was found wrong with a function of heights since it was first asked.
    pub(crate) fn found(&self) -> Option<Error> {
        let plain = |number: Number| Num(number).float();
        let point = |at: [Number; 2]| format!("x {}, z {}", plain(at[0]), plain(at[1]));
        Some(match self.land.get()?.fault()? {
            thrum_land::Fault::TwoAnswers { at, heights } => Error::refused(
                "T0632",
                "Terrain::shaped",
                format!(
                    "the height function gave {} and then {} at {}",
                    plain(heights[0]),
                    plain(heights[1]),
                    point(at)
                ),
                "Use the function's arguments and constants alone: no counter, clock or other \
                 value that changes.",
            ),
            thrum_land::Fault::Height { at, height } => super::refused(
                "terrain",
                format!(
                    "the height function gave {} at {}",
                    plain(height),
                    point(at)
                ),
            ),
        })
    }

    /// The ground as numbers, for one that [`Self::check`] finds sound.
    pub(crate) fn land(&self) -> &Arc<Land> {
        self.land.get_or_init(|| {
            let Grid { cell, heights, .. } = &*self.grid;
            let side = |count: usize| i32::try_from(count).unwrap_or(1) - 1;
            let heights = match heights {
                Shape::Heights(heights) => Heights::Grid(Arc::clone(heights)),
                &Shape::Function(height) => {
                    Heights::Rule(Box::new(move |x, z| height(Num(x), Num(z)).0))
                }
            };
            let origin = self.origin();
            let land = Land::new(
                [side(self.grid.width), side(self.grid.depth)],
                cell.0,
                [origin.x.0, origin.z.0],
                heights,
                self.soils
                    .iter()
                    .map(|soil| soil.lies(self.shore.as_ref()))
                    .collect(),
            );
            Arc::new(land.expect("a terrain that was checked is sound"))
        })
    }

    /// The soil there is most of at a point, or none off the ground.
    pub(super) fn soil_at(&self, at: Vec3) -> Option<SoilAsset> {
        let soil = self.land().soil_at(at.x.0, at.z.0)?;
        Some(self.soils.get(soil)?.made_of)
    }

    /// The name of the ground's shape. It takes every height.
    pub(crate) fn id(&self) -> u128 {
        *self.grid.id.get_or_init(|| {
            let size = [self.grid.width, self.grid.depth].map(|side| side as u64);
            let seed = size
                .iter()
                .fold(crate::data::schema_id("thrum::Terrain", &[]), |id, side| {
                    schema_hash(id, &side.to_le_bytes())
                });
            let seed = thrum_land::name(seed, &[self.grid.cell.0]);
            thrum_land::name(seed, &self.heights())
        })
    }

    /// Half of that name, for what has only so much room.
    #[expect(clippy::cast_possible_truncation, reason = "half of a hash is a hash")]
    pub(super) fn low_id(&self) -> u64 {
        self.id() as u64
    }

    /// Distance between neighbouring heights.
    pub(crate) fn cell(&self) -> Num {
        self.grid.cell
    }

    /// Heights along x, then along z.
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.grid.width, self.grid.depth)
    }

    /// Every height, with x varying fastest. Each cell is stood on as two triangles that share
    /// the edge from its lowest x and z to its highest, so it must be drawn as those two.
    pub(crate) fn heights(&self) -> Cow<'_, [Number]> {
        match &self.grid.heights {
            // A terrain that is not sound has heights too, and no land.
            Shape::Heights(heights) => Cow::Borrowed(heights),
            Shape::Function(_) => self.land().whole(),
        }
    }

    /// How many heights there are.
    pub(crate) fn count(&self) -> usize {
        self.grid.width * self.grid.depth
    }

    /// Where the first height stands.
    pub(crate) fn origin(&self) -> Vec3 {
        let reach = |count: usize| -(self.grid.cell * (Num::from(count) - 1) / 2);
        vec3(reach(self.grid.width), 0, reach(self.grid.depth))
    }

    /// The height of the ground over or under a point, or none off it.
    pub(super) fn surface(&self, at: Vec3) -> Option<Num> {
        self.land().surface(at.x.0, at.z.0).map(Num)
    }

    /// Its collision. What a scene declares is as large as a country, and makes a square of it when
    /// somebody comes there: it is said to reach as high and as low as the world does.
    pub(super) fn field(&self, declared: bool) -> std::result::Result<Heightfield, SourceError> {
        let side = |count: usize| i32::try_from(count).map_err(|_| SourceError::Layout);
        let size = [side(self.grid.width)?, side(self.grid.depth)?];
        let origin = crate::space3d::point(self.origin());
        match &self.grid.heights {
            Shape::Heights(heights) => {
                Heightfield::new(size[0], size[1], self.grid.cell.0, origin, heights.to_vec())
            }
            Shape::Function(_) => {
                let land = self.land();
                let range = if declared {
                    let far = Number::from_i32(thrum_sim3d::DOMAIN_BOUND);
                    [-far, far]
                } else {
                    land.range()
                };
                let tiles = Arc::new(Tiles(Arc::clone(land)));
                Heightfield::tiled(size[0], size[1], self.grid.cell.0, origin, tiles, range)
            }
        }
    }

    /// Whether both are of one shape. Two clones answer at once.
    pub(super) fn same_shape(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.grid, &other.grid)
            || match (&self.grid.heights, &other.grid.heights) {
                // Every height is asked for only where the first few agree.
                (Shape::Function(_), Shape::Function(_)) => self.land().same_heights(other.land()),
                _ => self.id() == other.id(),
            }
    }
}

impl PartialEq for Terrain {
    fn eq(&self, other: &Self) -> bool {
        self.soils == other.soils && self.same_shape(other)
    }
}

impl fmt::Debug for Terrain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Grid {
            width, depth, cell, ..
        } = &*self.grid;
        write!(f, "Terrain({width} by {depth} heights, {cell:?} apart)")
    }
}

impl ContentField for Terrain {
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let shape = ContentShape::Named(&["cell", "heights"]);
        let fields = input.clone().fields("Terrain", shape)?;
        fields.check(shape)?;
        let terrain = Self::from_heights(
            fields.named::<Vec<Vec<Num>>>("heights")?,
            fields.named::<Num>("cell")?,
        );
        match &terrain.grid.fault {
            Some(Fault::Field(fault) | Fault::Size(fault, _)) => Err(input.error("T0601", fault)),
            None => Ok(terrain),
        }
    }
}
