use std::{fmt, sync::Arc};

use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::{Heightfield, SourceError};

use crate::{
    Data, Ground, Material, Num, Result, Vec3,
    content::{ContentField, ContentInput, ContentShape},
    data::{DataReader, DataWriter, InvalidData, schema_hash},
    vec3,
};

/// The ground of a 3D level, as a grid of heights. What is drawn and what is stood on both come
/// from it.
///
/// A record holds one as `(cell: 1.0, heights: [[0.0, 0.0], [0.5, 1.0]])`.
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
    look: Dress,
}

/// What a terrain is made of, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dress {
    pub(crate) material: Material,
    /// The ground beside water and under it.
    pub(crate) shore: Option<Material>,
    /// Slopes over 35 degrees.
    pub(crate) steep: Option<Material>,
}

impl Dress {
    pub(super) fn write(self, writer: &mut DataWriter<'_, '_>) {
        self.material.write(writer);
        self.shore.write(writer);
        self.steep.write(writer);
    }

    pub(super) fn read(input: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        Ok(Self {
            material: Data::read(input)?,
            shore: Data::read(input)?,
            steep: Data::read(input)?,
        })
    }
}

impl From<Material> for Dress {
    fn from(material: Material) -> Self {
        Self {
            material,
            shore: None,
            steep: None,
        }
    }
}

/// The most heights a side of a terrain that a function shapes may have.
const SHAPED_LIMIT: usize = 4_096;

struct Grid {
    /// Hash of the grid. Two terrains of the same heights are one ground, whatever it is made of.
    id: u128,
    cell: Num,
    width: usize,
    depth: usize,
    heights: Vec<Num>,
    fault: Option<String>,
}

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
        let mut heights = Vec::new();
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
            fault = Some(format!("cell: {cell:?} is not a distance"));
        }
        Self::new(cell, width, depth, heights, fault)
    }

    /// Level ground so many metres across, at height zero, for water to lie in.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _meadow = Terrain::flat(128).material(Color::hex(0x6f8f4a));
    /// ```
    pub fn flat(size: impl Into<Num>) -> Self {
        let size = size.into();
        Self::shaped(size, (size / 512).max(1), |_, _| Num::ZERO)
    }

    /// Ground so many metres across whose height at each `x` and `z` a function gives. It has a
    /// height every `cell` metres, and is centred on the origin.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// // A bowl whose edge is 4 m above its middle.
    /// let _bowl = Terrain::shaped(40, 1, |x, z| (x * x + z * z) / 100);
    /// ```
    pub fn shaped(
        size: impl Into<Num>,
        cell: impl Into<Num>,
        height: impl Fn(Num, Num) -> Num,
    ) -> Self {
        let (size, cell) = (size.into(), cell.into());
        let cells = (size / cell).round();
        // Written so that a size that is no number is refused.
        if !(cells >= 1 && cells < Num::from(SHAPED_LIMIT)) {
            let fault = format!(
                "size: {size:?} m in cells of {cell:?} is not 1 to {} cells a side",
                SHAPED_LIMIT - 1
            );
            return Self::new(cell, 0, 0, Vec::new(), Some(fault));
        }
        let side = usize::try_from(cells.to_i32()).unwrap_or(0) + 1;
        let at = |index: usize| cell * (Num::from(index) - cells / 2);
        let height = &height;
        Self::from_heights(
            (0..side).map(|row| (0..side).map(move |column| height(at(column), at(row)))),
            cell,
        )
    }

    /// What a terrain is made of until it is given a material: the same as flat ground.
    pub(crate) fn plain() -> Material {
        Ground::flat().material
    }

    fn new(
        cell: Num,
        width: usize,
        depth: usize,
        heights: Vec<Num>,
        fault: Option<String>,
    ) -> Self {
        let hash = |hash, value: Num| schema_hash(hash, &value.0.to_bits().to_le_bytes());
        let size = [width, depth].map(|side| side as u64);
        let seed = size
            .iter()
            .fold(crate::data::schema_id("thrum::Terrain", &[]), |id, side| {
                schema_hash(id, &side.to_le_bytes())
            });
        let id = heights.iter().copied().fold(hash(seed, cell), hash);
        Self {
            grid: Arc::new(Grid {
                id,
                cell,
                width,
                depth,
                heights,
                fault,
            }),
            look: Self::plain().into(),
        }
    }

    /// Make the ground of a material, or of a colour for a matte one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _sand = Terrain::from_heights([[0, 0], [0, 1]], 4).material(Color::hex(0xd8c08a));
    /// ```
    #[must_use]
    pub fn material(mut self, material: impl Into<Material>) -> Self {
        self.look.material = material.into();
        self
    }

    /// Make the ground beside water, and under it, of another material.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _sandy = Terrain::flat(128).shore(Color::hex(0xcbb98a));
    /// ```
    #[must_use]
    pub fn shore(mut self, material: impl Into<Material>) -> Self {
        self.look.shore = Some(material.into());
        self
    }

    /// Make slopes of more than 35 degrees of another material.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _rocky = Terrain::shaped(64, 1, |x, _| x * x / 40).steep(Color::hex(0x7d776c));
    /// ```
    #[must_use]
    pub fn steep(mut self, material: impl Into<Material>) -> Self {
        self.look.steep = Some(material.into());
        self
    }

    /// What the ground is drawn with.
    pub(crate) const fn shown(&self) -> Dress {
        self.look
    }

    pub(super) const fn dressed(mut self, look: Dress) -> Self {
        self.look = look;
        self
    }

    /// This ground at other heights, as many as it has.
    pub(super) fn with_heights(&self, heights: Vec<Num>) -> Self {
        let (width, depth) = self.size();
        Self::new(self.cell(), width, depth, heights, None).dressed(self.look)
    }

    pub(super) fn read(cell: Num, width: usize, heights: Vec<Num>) -> Option<Self> {
        let sound = width >= 2 && heights.len() >= 2 * width && heights.len().is_multiple_of(width);
        let depth = heights.len() / width.max(1);
        (sound
            && cell.0.is_finite()
            && cell > 0
            && heights.iter().all(|height| height.0.is_finite()))
        .then(|| Self::new(cell, width, depth, heights, None))
    }

    /// Why no level can stand on this grid, naming the field at fault.
    pub(super) fn fault(&self) -> Option<&str> {
        self.grid.fault.as_deref()
    }

    /// The name of the ground's shape.
    pub(crate) fn id(&self) -> u128 {
        self.grid.id
    }

    /// Half of that name, for what has only so much room.
    #[expect(clippy::cast_possible_truncation, reason = "half of a hash is a hash")]
    pub(super) fn low_id(&self) -> u64 {
        self.grid.id as u64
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
    pub(crate) fn heights(&self) -> &[Num] {
        &self.grid.heights
    }

    /// Where the first height stands.
    pub(crate) fn origin(&self) -> Vec3 {
        let reach = |count: usize| -(self.grid.cell * (Num::from(count) - 1) / 2);
        vec3(reach(self.grid.width), 0, reach(self.grid.depth))
    }

    pub(super) fn field(&self) -> std::result::Result<Heightfield, SourceError> {
        let side = |count: usize| i32::try_from(count).map_err(|_| SourceError::Layout);
        Heightfield::new(
            side(self.grid.width)?,
            side(self.grid.depth)?,
            self.grid.cell.0,
            crate::space3d::point(self.origin()),
            self.grid
                .heights
                .iter()
                .map(|height| -> Number { height.0 })
                .collect(),
        )
    }
}

impl PartialEq for Terrain {
    fn eq(&self, other: &Self) -> bool {
        self.grid.id == other.grid.id && self.look == other.look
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
        match terrain.fault() {
            Some(fault) => Err(input.error("T0601", fault)),
            None => Ok(terrain),
        }
    }
}
