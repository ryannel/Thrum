use std::fmt;

use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::{ConvexHull, Shape, Vector3};

use super::hull::HullPart;
use crate::{
    Data, Layer, Num, Rot3, Transform3d, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    physics3d::turn_of,
    vec3,
};

/// The most parts a compound collider holds.
pub(crate) const MAX_PARTS: usize = 8;

#[derive(Data, Copy)]
pub(crate) enum Solid {
    Sphere(Num),
    /// The radius, and half the length between the two cap centres.
    Capsule(Num, Num),
    /// Half the width, height and depth.
    Cuboid(Vec3),
    /// One hull of a model.
    Hull(HullPart),
}

/// One solid of a collider, placed about the entity.
#[derive(Data, Copy)]
pub(crate) struct Part {
    pub(crate) solid: Solid,
    pub(crate) offset: Vec3,
    pub(crate) turn: Rot3,
}

impl Part {
    /// The solid in world space, under an entity's pose.
    pub(crate) fn placed(&self, pose: Transform3d) -> Shape {
        let centre = self.centre(pose);
        let turn = pose.rotation * self.turn;
        let size = pose.scale.abs();
        match self.solid {
            Solid::Sphere(radius) => Shape::Sphere {
                center: point(centre),
                radius: (radius * size).0,
            },
            Solid::Capsule(radius, half) => {
                let axis = turn.rotate(Vec3::UP * (half * size));
                Shape::Capsule {
                    ends: [point(centre - axis), point(centre + axis)],
                    radius: (radius * size).0,
                }
            }
            Solid::Cuboid(half) => Shape::Cuboid {
                center: point(centre),
                half_edges: edges(half * size).map(|edge| point(turn.rotate(edge))),
            },
            Solid::Hull(hull) => {
                let turn = turn_of(turn).to_unit_turn();
                hull.scaled(size).place(point(centre), turn)
            }
        }
    }

    pub(crate) fn centre(&self, pose: Transform3d) -> Vec3 {
        pose.position + pose.rotation.rotate(self.offset * pose.scale)
    }

    /// Distance from the part's centre to its farthest point.
    pub(crate) fn reach(&self) -> Num {
        match self.solid {
            Solid::Sphere(radius) => radius,
            Solid::Capsule(radius, half) => radius + half,
            Solid::Cuboid(half) => half.length(),
            Solid::Hull(hull) => hull.reach(),
        }
    }

    /// Why nothing can meet this solid, if its size is the reason.
    fn fault(&self) -> Option<String> {
        let (what, sizes) = match self.solid {
            Solid::Sphere(radius) => ("the radius of a sphere", [radius; 3]),
            Solid::Capsule(radius, half) => ("the radius of a capsule", [radius, half, half]),
            Solid::Cuboid(half) => ("a side of a cuboid", [half.x, half.y, half.z]),
            Solid::Hull(hull) => ("a side of a model", hull.sides()),
        };
        let bad = |size: &&Num| !size.0.is_finite() || **size < 0;
        let size = sizes.iter().find(bad)?;
        let why = if size.0.is_finite() {
            "negative"
        } else {
            "not finite"
        };
        Some(format!("{what} is {why}"))
    }

    /// How far over its entity's place the solid reaches, under this pose.
    fn highest(&self, pose: Transform3d) -> Num {
        let turn = pose.rotation * self.turn;
        let size = pose.scale.abs();
        let up = match self.solid {
            Solid::Sphere(radius) => radius,
            Solid::Capsule(radius, half) => radius + turn.rotate(Vec3::UP * half).y.abs(),
            Solid::Cuboid(half) => edges(half)
                .into_iter()
                .fold(Num::ZERO, |sum, edge| sum + turn.rotate(edge).y.abs()),
            Solid::Hull(hull) => hull.height(turn)[1],
        };
        (self.centre(pose) - pose.position).y + up * size
    }

    fn lowest(&self) -> Num {
        let down = match self.solid {
            Solid::Sphere(radius) => radius,
            Solid::Capsule(radius, half) => radius + self.turn.rotate(Vec3::UP * half).y.abs(),
            Solid::Cuboid(half) => edges(half)
                .into_iter()
                .fold(Num::ZERO, |sum, edge| sum + self.turn.rotate(edge).y.abs()),
            Solid::Hull(hull) => -hull.height(self.turn)[0],
        };
        self.offset.y - down
    }
}

fn edges(half: Vec3) -> [Vec3; 3] {
    [vec3(half.x, 0, 0), vec3(0, half.y, 0), vec3(0, 0, half.z)]
}

pub(crate) fn point(at: Vec3) -> Vector3 {
    Vector3::new(at.x.0, at.y.0, at.z.0)
}

pub(crate) fn from_point(at: Vector3) -> Vec3 {
    let axis = |value: Number| Num(value);
    vec3(axis(at.x), axis(at.y), axis(at.z))
}

/// The solids of a collider. The count can pass the eight held, so that the first query to
/// meet such a collider can say how many it was given.
#[derive(Clone, Copy)]
pub(crate) struct Parts {
    held: [Part; MAX_PARTS],
    count: u8,
}

impl Parts {
    fn new(parts: impl IntoIterator<Item = Part>) -> Self {
        let mut held = [Part {
            solid: Solid::Sphere(Num::ZERO),
            offset: Vec3::ZERO,
            turn: Rot3::IDENTITY,
        }; MAX_PARTS];
        let mut count = 0_u8;
        for part in parts {
            if let Some(slot) = held.get_mut(usize::from(count)) {
                *slot = part;
            }
            count = count.saturating_add(1);
        }
        Self { held, count }
    }

    fn used(count: u8) -> usize {
        usize::from(count).min(MAX_PARTS)
    }
}

impl fmt::Debug for Parts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(&self.held[..Self::used(self.count)])
            .finish()
    }
}

impl PartialEq for Parts {
    fn eq(&self, other: &Self) -> bool {
        let used = Self::used(self.count);
        self.count == other.count && self.held[..used] == other.held[..used]
    }
}

/// What a part was before there were hulls. One without a hull is still written as it was, so a
/// collider keeps the name it had, and every run that was kept of a game with one still holds.
const BEFORE_HULLS: u128 = {
    let solid = schema_id(
        concat!(
            module_path!(),
            "::SolidSphere(Num) Capsule(Num, Num) Cuboid(Vec3)"
        ),
        &[
            Num::SCHEMA_ID,
            Num::SCHEMA_ID,
            Num::SCHEMA_ID,
            Vec3::SCHEMA_ID,
        ],
    );
    schema_id(Part::SCHEMA, &[solid, Vec3::SCHEMA_ID, Rot3::SCHEMA_ID])
};

// Only the parts in use are written, so a plain collider costs a plain collider's bytes.
impl Data for Parts {
    const SCHEMA: &'static str = "thrum::space3d::Parts(u8, [Part])";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[BEFORE_HULLS]);
    const MAX_ENCODED_BYTES: usize = 1 + MAX_PARTS * Part::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        let used = Self::used(self.count);
        self.count == other.count
            && self.held[..used]
                .iter()
                .zip(&other.held[..used])
                .all(|(a, b)| a.same_encoding(b))
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.count.write(writer);
        for part in &self.held[..Self::used(self.count)] {
            part.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let count = u8::read(reader)?;
        let mut parts = Self::new([]);
        for part in &mut parts.held[..Self::used(count)] {
            *part = Part::read(reader)?;
        }
        parts.count = count;
        Ok(parts)
    }
}

/// A shape that detects contact in space.
///
/// It is centred on its entity until a call places it otherwise. The calls that place it act in
/// the order they are written, each on the shape as it then stands.
#[derive(crate::Component)]
/// ```
/// use thrum::prelude::*;
/// let hero = Collider3d::capsule(0.35, 1.8).standing().on(Layer::new("heroes"));
/// assert_eq!(hero, Collider3d::capsule(0.35, 1.8).offset(0, 0.9, 0).on(Layer::new("heroes")));
/// ```
pub struct Collider3d {
    parts: Parts,
    layer: Layer,
    sensor: bool,
}

impl Collider3d {
    fn new(solid: Solid) -> Self {
        Self::of(&Parts::new([Part {
            solid,
            offset: Vec3::ZERO,
            turn: Rot3::IDENTITY,
        }]))
    }

    const fn of(parts: &Parts) -> Self {
        Self {
            parts: *parts,
            layer: Layer::new("default"),
            sensor: false,
        }
    }

    /// A ball by its radius.
    /// ```
    /// use thrum::prelude::*;
    /// let _ball = Collider3d::sphere(0.5);
    /// ```
    pub fn sphere(radius: impl Into<Num>) -> Self {
        Self::new(Solid::Sphere(radius.into()))
    }

    /// An upright capsule by its radius and full height, including caps.
    /// ```
    /// use thrum::prelude::*;
    /// let _walker = Collider3d::capsule(0.35, 1.8).standing();
    /// ```
    pub fn capsule(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        let radius = radius.into();
        Self::new(Solid::Capsule(radius, (height.into() / 2 - radius).max(0)))
    }

    /// A box by its full width, height and depth.
    /// ```
    /// use thrum::prelude::*;
    /// let _crate = Collider3d::cuboid(1, 1, 1);
    /// ```
    pub fn cuboid(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> Self {
        Self::new(Solid::Cuboid(vec3(x, y, z) / 2))
    }

    /// The hulls of a model that is sized by `size`, about its own origin.
    pub(crate) fn hulls(hulls: &[&'static ConvexHull], size: Vec3) -> Self {
        Self::of(&Parts::new(hulls.iter().map(|hull| {
            let (hull, offset) = HullPart::new(hull, size);
            Part {
                solid: Solid::Hull(hull),
                offset,
                turn: Rot3::IDENTITY,
            }
        })))
    }

    /// One shape made of up to eight others, each placed about the entity. The whole is on one
    /// layer, named on the compound, whatever its parts say.
    /// ```
    /// use thrum::prelude::*;
    /// let _table = Collider3d::compound(&[
    ///     Collider3d::cuboid(2, 0.1, 1).offset(0, 0.9, 0),
    ///     Collider3d::cuboid(0.2, 0.9, 0.2).standing(),
    /// ]);
    /// ```
    pub fn compound(parts: &[Self]) -> Self {
        let mut whole = Parts::new(parts.iter().flat_map(|part| part.parts().iter().copied()));
        whole.count = parts
            .iter()
            .fold(0, |sum, part| part.parts.count.saturating_add(sum));
        Self::of(&whole)
    }

    fn each(mut self, change: impl Fn(&mut Part)) -> Self {
        self.parts.held[..Parts::used(self.parts.count)]
            .iter_mut()
            .for_each(change);
        self
    }

    /// Raise the shape until its lowest point is at the entity's origin, so that the entity's
    /// position is where it stands.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let feet = Collider3d::cuboid(1, 2, 1).standing();
    /// assert_eq!(feet, Collider3d::cuboid(1, 2, 1).offset(0, 1, 0));
    /// ```
    pub fn standing(self) -> Self {
        let lowest = self.lowest();
        self.each(|part| part.offset.y -= lowest)
    }

    /// The height of its lowest point.
    pub(crate) fn lowest(&self) -> Num {
        let parts = self.parts().iter().map(Part::lowest);
        parts.reduce(Num::min).unwrap_or(Num::ZERO)
    }

    /// Shift the shape from where it now stands about its entity's origin.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _reach = Collider3d::sphere(0.25).offset(0, 1, -0.5);
    /// ```
    pub fn offset(self, x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> Self {
        let shift = vec3(x, y, z);
        self.each(|part| part.offset += shift)
    }

    /// Turn the shape about its entity's origin.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _gate = Collider3d::cuboid(4, 3, 0.2).turned(Rot3::about_y(Angle::degrees(45)));
    /// ```
    pub fn turned(self, rotation: Rot3) -> Self {
        self.each(|part| {
            part.offset = rotation.rotate(part.offset);
            part.turn = rotation * part.turn;
        })
    }

    /// Put the shape on a named collision layer.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _coin = Collider3d::sphere(0.25).on(Layer::new("coins"));
    /// ```
    pub const fn on(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }

    /// Let moves pass through the shape. Every query still finds it.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let _doorway = Collider3d::cuboid(2, 3, 1).on(Layer::new("doors")).sensor();
    /// ```
    pub const fn sensor(mut self) -> Self {
        self.sensor = true;
        self
    }

    /// Set whether moves stop at the shape, as they do unless [`sensor`](Self::sensor) said otherwise.
    /// ```
    /// use thrum::prelude::*;
    /// fn fade(mut ghosts: Query<&mut Collider3d>, by_day: bool) {
    ///     for body in &mut ghosts { body.set_solid(!by_day); }
    /// }
    /// ```
    pub const fn set_solid(&mut self, solid: bool) {
        self.sensor = !solid;
    }

    /// Whether moves stop at the shape.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(!Collider3d::sphere(1).sensor().is_solid());
    /// ```
    pub const fn is_solid(&self) -> bool {
        !self.sensor
    }

    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts.held[..Parts::used(self.parts.count)]
    }

    pub(crate) const fn layer(&self) -> Layer {
        self.layer
    }

    /// How far over its entity's place the body reaches, under this pose.
    pub(crate) fn top(&self, pose: Transform3d) -> Num {
        let parts = self.parts().iter();
        parts.fold(Num::ZERO, |top, part| top.max(part.highest(pose)))
    }

    pub(crate) const fn is_sensor(&self) -> bool {
        self.sensor
    }

    /// Why no query can use this shape, if its parts are the reason.
    pub(crate) fn fault(&self) -> Option<String> {
        let count = usize::from(self.parts.count);
        if count == 0 {
            Some("the compound has no parts".to_owned())
        } else if count > MAX_PARTS {
            Some(format!(
                "the compound has {count} parts where {MAX_PARTS} fit"
            ))
        } else {
            self.parts().iter().find_map(Part::fault)
        }
    }
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::*;
    use crate::Angle;

    #[test]
    fn a_collider_writes_only_its_parts_and_reads_them_back() {
        let plain = Collider3d::capsule(0.35, 1.8).standing();
        let table = Collider3d::compound(&[
            Collider3d::cuboid(2, 0.1, 1).offset(0, 1, 0),
            Collider3d::sphere(1).turned(Rot3::facing(vec3(1, 1, 0))),
        ])
        .on(Layer::new("props"))
        .sensor();
        let mut sizes = Vec::new();
        for collider in [plain, table] {
            let mut bytes = StateBytes::new(Collider3d::MAX_ENCODED_BYTES);
            bytes.record(|digest| collider.write(&mut DataWriter::new(digest)));
            let bytes = bytes.into_bytes().unwrap();
            let mut input = StateReader::new(&bytes, bytes.len()).unwrap();
            let read = Collider3d::read(&mut DataReader::new(&mut input)).unwrap();
            assert!(input.is_finished() && read.same_encoding(&collider) && read == collider);
            sizes.push(bytes.len());
        }
        assert!(sizes[0] < 64, "{sizes:?}");
    }

    #[test]
    fn placing_calls_act_in_the_order_written() {
        let lying = Collider3d::capsule(0.5, 3).turned(Rot3::facing(Vec3::UP));
        let foot = lying.standing().parts()[0].offset;
        assert!(foot.distance(vec3(0, 0.5, 0)) < 0.001, "{foot:?}");
        let quarter = Rot3::about_y(Angle::degrees(90));
        let swung = Collider3d::sphere(1).offset(1, 0, 0).turned(quarter);
        assert!(swung.parts()[0].offset.distance(vec3(0, 0, -1)) < 0.001);
        let nested = Collider3d::compound(&[Collider3d::compound(&[swung; 5]), swung]);
        assert_eq!(nested.parts().len(), 6);
        assert!(nested.fault().is_none());
        assert!(Collider3d::compound(&[swung; 9]).fault().is_some());
    }
}
