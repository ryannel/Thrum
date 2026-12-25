//! The water a rule pours into a level, and what the level answers about it.
//!
//! A level keeps only what the rule asked for. [`survey`](super::survey) finds the levels, cuts the
//! beds and works out the currents from it and the terrain, the same on every machine.

use std::sync::Arc;

use thrum_core::profile::{StateDecodeError, StateEncode};

use super::{Level3d, LevelMut3d, Solid};
use crate::{
    Data, Error, LevelPiece, Num, Result, Vec3,
    content::{ContentField, ContentInput, ContentShape},
    data::{DataReader, DataWriter},
    num,
    solid_layer::Feel,
};

/// The most points a river's course may have, and the most waters a level holds.
pub(super) const COURSE_LIMIT: usize = 256;

/// A place on the ground, by its `x` and `z`. A pair of numbers makes one, and so does a [`Vec3`],
/// whose height is ignored.
///
/// ```
/// use thrum::prelude::*;
/// let _lakes = [Water::lake((4, -2.5)), Water::lake(vec3(4, 0, -2.5))];
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundPoint {
    pub(crate) x: Num,
    pub(crate) z: Num,
}

impl<X: Into<Num>, Z: Into<Num>> From<(X, Z)> for GroundPoint {
    fn from((x, z): (X, Z)) -> Self {
        Self {
            x: x.into(),
            z: z.into(),
        }
    }
}

impl From<Vec3> for GroundPoint {
    fn from(at: Vec3) -> Self {
        Self { x: at.x, z: at.z }
    }
}

impl GroundPoint {
    pub(super) fn metres(self) -> [f64; 2] {
        [self.x, self.z].map(|axis| f64::from(axis.float()))
    }

    fn said(self) -> String {
        format!("({}, {})", self.x.float(), self.z.float())
    }

    fn write(self, writer: &mut DataWriter<'_, '_>) {
        self.x.write(writer);
        self.z.write(writer);
    }

    fn read(input: &mut DataReader<'_, '_>) -> std::result::Result<Self, crate::data::InvalidData> {
        Ok(Self {
            x: Num::read(input)?,
            z: Num::read(input)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Lake {
        at: GroundPoint,
        /// The hollow to dig first, by its radius and depth.
        dug: Option<(Num, Num)>,
        /// The surface, or none for just short of running over.
        height: Option<Num>,
    },
    River {
        along: Arc<[GroundPoint]>,
        width: Num,
        depth: Num,
    },
}

/// A lake or a river to [`pour`](LevelMut3d::pour) into a level that has a
/// [`Terrain`](crate::Terrain).
///
/// A content record holds one as `Lake(at: (0, 60))` or `River(along: [(6, -120), (0, 20)], width: 6)`.
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn build(mut level: LevelMut3d) {
///     level.load(&Terrain::flat(128), GROUND);
///     level.pour(Water::lake((0, 0)).dug(20, 3));
///     level.pour(Water::river([(-50, 40), (-30, 0), (-8, 0)]).width(5));
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Water {
    pub(super) kind: Kind,
}

#[cfg(all(feature = "dev", feature = "play"))]
impl Water {
    pub(super) const fn called(&self) -> &'static str {
        match self.kind {
            Kind::Lake { .. } => "lake",
            Kind::River { .. } => "river",
        }
    }

    /// How far a place is outside the hollow that was dug for a lake, or a river's banks, in
    /// metres, and less than nothing inside a hollow. One that was not dug counts from its middle.
    pub(super) fn away(&self, [x, z]: [f64; 2]) -> f64 {
        let from = |[a, b]: [f64; 2]| (a - x).hypot(b - z);
        match &self.kind {
            Kind::Lake { at, dug, .. } => {
                from(at.metres()) - dug.map_or(0.0, |(radius, _)| f64::from(radius.float()))
            }
            Kind::River { along, width, .. } => {
                let nearest = along.windows(2).map(|pair| {
                    let [a, b] = [pair[0].metres(), pair[1].metres()];
                    let way = [b[0] - a[0], b[1] - a[1]];
                    let length = way[0] * way[0] + way[1] * way[1];
                    let along = (x - a[0]) * way[0] + (z - a[1]) * way[1];
                    let share = (along / length.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
                    from([a[0] + way[0] * share, a[1] + way[1] * share])
                });
                let nearest = nearest.fold(f64::INFINITY, f64::min);
                (nearest - f64::from(width.float()) / 2.0).max(0.0)
            }
        }
    }
}

impl Water {
    /// A lake that fills the hollow around a place, to 0.3 m short of where it would run over.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _lake = Water::lake((0, 60));
    /// ```
    pub fn lake(at: impl Into<GroundPoint>) -> Self {
        Self {
            kind: Kind::Lake {
                at: at.into(),
                dug: None,
                height: None,
            },
        }
    }

    /// Dig the lake's hollow first, so deep in the middle, and fill it to 0.3 m below the lowest
    /// ground around it. The shore wanders: it is nowhere further from the middle than `radius`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _pond = Water::lake((0, 0)).dug(20, 3);
    /// ```
    #[must_use]
    pub fn dug(mut self, radius: impl Into<Num>, depth: impl Into<Num>) -> Self {
        if let Kind::Lake { dug, .. } = &mut self.kind {
            *dug = Some((radius.into(), depth.into()));
        }
        self
    }

    /// Put the lake's surface at a height of the world.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _low = Water::lake((0, 60)).height(1.5);
    /// ```
    #[must_use]
    pub fn height(mut self, y: impl Into<Num>) -> Self {
        if let Kind::Lake { height, .. } = &mut self.kind {
            *height = Some(y.into());
        }
        self
    }

    /// A river that follows a line, from its source to its end. It cuts its own bed and finds its
    /// height from the ground under the line. It ends in a lake, in a river poured before it or
    /// where the terrain does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _brook = Water::river([(6, -120), (-8, -70), (8, -20), (0, 20)]).width(4).depth(0.4);
    /// ```
    pub fn river<P: Into<GroundPoint>>(along: impl IntoIterator<Item = P>) -> Self {
        Self {
            kind: Kind::River {
                along: along.into_iter().map(Into::into).collect(),
                width: Num::from(6),
                depth: num(0.6),
            },
        }
    }

    /// How wide the river is from bank to bank, 6 m unless said. Its banks wander inside that.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _broad = Water::river([(0, -60), (0, 60)]).width(14);
    /// ```
    #[must_use]
    pub fn width(mut self, metres: impl Into<Num>) -> Self {
        if let Kind::River { width, .. } = &mut self.kind {
            *width = metres.into();
        }
        self
    }

    /// How deep the river is in the middle, 0.6 m unless said. A deeper river also runs faster.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _deep = Water::river([(0, -60), (0, 60)]).width(14).depth(1.6);
    /// ```
    #[must_use]
    pub fn depth(mut self, metres: impl Into<Num>) -> Self {
        if let Kind::River { depth, .. } = &mut self.kind {
            *depth = metres.into();
        }
        self
    }

    /// Why this is no water, naming the argument at fault.
    fn fault(&self) -> Option<String> {
        let places = match &self.kind {
            Kind::Lake { at, .. } => std::slice::from_ref(at),
            Kind::River { along, .. } => along,
        };
        if let Some(index) = places
            .iter()
            .position(|at| !(at.x.0.is_finite() && at.z.0.is_finite()))
        {
            return Some(format!("point {index} is not a place"));
        }
        // The same bound as the rest of a level has. What is worked out along a river takes time by
        // its length, so one that goes on for ever would never be done.
        let bound = Num::from(thrum_sim3d::DOMAIN_BOUND);
        if let Some(index) = places
            .iter()
            .position(|at| at.x.abs() > bound || at.z.abs() > bound)
        {
            return Some(format!(
                "point {index} is over 32,768 m from the origin on an axis"
            ));
        }
        let size = |name: &str, metres: Num| {
            (!metres.0.is_finite() || metres <= 0 || metres > bound)
                .then(|| format!("{name}: {} m is not a size", metres.float()))
        };
        match &self.kind {
            Kind::Lake { dug, height, .. } => dug
                .and_then(|(radius, depth)| {
                    size("dug, radius", radius).or_else(|| size("dug, depth", depth))
                })
                .or_else(|| {
                    height
                        .is_some_and(|y| !y.0.is_finite())
                        .then(|| "height is not a number".to_owned())
                }),
            Kind::River {
                along,
                width,
                depth,
            } => size("width", *width)
                .or_else(|| size("depth", *depth))
                .or_else(|| {
                    (!(2..=COURSE_LIMIT).contains(&along.len())).then(|| {
                        format!(
                            "a course has 2 to {COURSE_LIMIT} points, and this one has {}",
                            along.len()
                        )
                    })
                }),
        }
    }

    /// The error of water that cannot be poured.
    pub(super) fn refused(&self, reason: String) -> Error {
        match &self.kind {
            Kind::Lake { at, dug, .. } => Error::refused(
                "T0620",
                format!("the lake at {}", at.said()),
                reason,
                if dug.is_some() {
                    "Dig it deeper or wider, or use a terrain of smaller cells."
                } else {
                    "Dig a hollow with .dug(radius, depth), or put the surface lower with .height(y)."
                },
            ),
            Kind::River { along, .. } => Error::refused(
                "T0621",
                along.first().map_or_else(
                    || "a river".to_owned(),
                    |at| format!("the river from {}", at.said()),
                ),
                reason,
                "Move the river's points, change its width, or use a terrain of smaller cells.",
            ),
        }
    }

    pub(super) fn write(&self, writer: &mut DataWriter<'_, '_>) {
        match &self.kind {
            Kind::Lake { at, dug, height } => {
                0_u8.write(writer);
                at.write(writer);
                dug.write(writer);
                height.write(writer);
            }
            Kind::River {
                along,
                width,
                depth,
            } => {
                1_u8.write(writer);
                (along.len() as u64).write(writer);
                for at in along.iter() {
                    at.write(writer);
                }
                width.write(writer);
                depth.write(writer);
            }
        }
    }

    pub(super) fn read(
        input: &mut DataReader<'_, '_>,
    ) -> std::result::Result<Self, StateDecodeError> {
        let invalid = |_| StateDecodeError::Invalid;
        let kind = match u8::read(input).map_err(invalid)? {
            0 => Kind::Lake {
                at: GroundPoint::read(input).map_err(invalid)?,
                dug: Data::read(input).map_err(invalid)?,
                height: Data::read(input).map_err(invalid)?,
            },
            1 => {
                let count = usize::try_from(u64::read(input).map_err(invalid)?)
                    .ok()
                    .filter(|count| *count <= COURSE_LIMIT)
                    .ok_or(StateDecodeError::Limit)?;
                Kind::River {
                    along: (0..count)
                        .map(|_| GroundPoint::read(input))
                        .collect::<std::result::Result<_, _>>()
                        .map_err(invalid)?,
                    width: Num::read(input).map_err(invalid)?,
                    depth: Num::read(input).map_err(invalid)?,
                }
            }
            _ => return Err(StateDecodeError::Invalid),
        };
        let water = Self { kind };
        if water.fault().is_some() {
            return Err(StateDecodeError::Invalid);
        }
        Ok(water)
    }
}

impl ContentField for Water {
    fn sample() -> Option<String> {
        Some("Lake(at: (0.0, 60.0))".into())
    }

    fn decode(input: ContentInput<'_>) -> Result<Self> {
        const LAKE: ContentShape = ContentShape::Named(&["at", "dug", "height"]);
        const RIVER: ContentShape = ContentShape::Named(&["along", "width", "depth"]);
        let variants: &[(&str, ContentShape)] = &[("Lake", LAKE), ("River", RIVER)];
        let (kind, fields) = input.clone().variant("Water", variants)?;
        let mut water = if kind == 0 {
            let mut lake = Self::lake(fields.named::<(Num, Num)>("at")?);
            if let Some((radius, depth)) = fields.optional::<(Num, Num)>("dug")? {
                lake = lake.dug(radius, depth);
            }
            lake
        } else {
            Self::river(fields.named::<Vec<(Num, Num)>>("along")?)
        };
        if let Some(height) = fields.optional::<Num>("height")? {
            water = water.height(height);
        }
        if let Some(width) = fields.optional::<Num>("width")? {
            water = water.width(width);
        }
        if let Some(depth) = fields.optional::<Num>("depth")? {
            water = water.depth(depth);
        }
        match water.fault() {
            Some(fault) => Err(input.error("T0601", fault)),
            None => Ok(water),
        }
    }
}

/// The water at a place, from [`Level3d::water`].
///
/// ```
/// use thrum::prelude::*;
/// fn swims(at: Vec3, water: WaterAt) -> bool { water.height - at.y > num(1.2) }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterAt {
    /// The height of the still surface. Waves are only drawn.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn covers(water: WaterAt, at: Vec3) -> bool { at.y < water.height }
    /// ```
    pub height: Num,
    /// From the surface down to the bed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn can_dive(water: WaterAt) -> bool { water.depth > 2 }
    /// ```
    pub depth: Num,
    /// The current, in metres a second. Zero in a lake, but where a river runs into it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn carried(water: WaterAt, tick: Tick) -> Vec3 { water.flow * tick.dt() }
    /// ```
    pub flow: Vec3,
}

impl Level3d<'_> {
    /// The water at a place, or nothing on dry land. What is above or under the surface makes no
    /// difference.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn drift(level: Level3d, mut leaves: Query<&mut Transform3d, With<Player>>, tick: Tick) {
    ///     for at in &mut leaves {
    ///         if let Some(water) = level.water(at.position) {
    ///             at.position += water.flow * tick.dt();
    ///             at.position.y = water.height;
    ///         }
    ///     }
    /// }
    /// ```
    pub fn water(&self, place: impl Into<GroundPoint>) -> Option<WaterAt> {
        let place = place.into();
        self.built.flooded.as_ref()?.water([place.x, place.z])
    }
}

impl LevelMut3d<'_> {
    /// Pour a lake or a river. The level needs a terrain for it to lie on, so
    /// [`load`](Self::load) that first. The ground is cut to hold the water, and closes when the
    /// piece is removed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn build(mut level: LevelMut3d) {
    ///     level.load(&Terrain::flat(128), GROUND);
    ///     level.pour(Water::lake((0, 0)).dug(20, 3));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn pour(&mut self, water: Water) -> LevelPiece {
        if let Some(fault) = water.fault() {
            self.refuse(water.refused(fault));
            return LevelPiece(0);
        }
        self.push(Solid::Water(water), Feel::default())
    }
}
