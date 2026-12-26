//! One hull of a model as a part of a collider.

use std::fmt;

use thrum_scenery::Hull;
use thrum_sim3d::{ConvexHull, PartShape, Vector3};

use super::collider::{from_point, point};
use crate::{
    Data, Num, Rot3, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    vec3,
};

/// A solid with flat faces about the middle of its mass, which the program keeps for good.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct HullPart {
    hull: &'static ConvexHull,
    /// How many times as large as its model's file it is.
    size: Vec3,
}

impl HullPart {
    /// A hull of a model's file, or none for one that no body can be made of.
    pub(crate) fn of(hull: &Hull) -> Option<&'static ConvexHull> {
        let corner = |&corner: &[f32; 3]| point(crate::scenery::place(corner));
        let corners: Vec<_> = hull.corners.iter().map(corner).collect();
        crate::scenery::keep_hull(&corners, &hull.faces)
    }

    /// The part, and where its middle is from the model's origin.
    pub(crate) fn new(hull: &'static ConvexHull, size: Vec3) -> (Self, Vec3) {
        let middle = from_point(hull.middle());
        let middle = vec3(middle.x * size.x, middle.y * size.y, middle.z * size.z);
        (Self { hull, size }, middle)
    }

    pub(crate) fn sides(&self) -> [Num; 3] {
        [self.size.x, self.size.y, self.size.z]
    }

    /// The same as a part of a body, at its entity's scale.
    pub(crate) fn scaled(&self, scale: Num) -> PartShape {
        PartShape::Hull {
            hull: self.hull,
            size: point(self.size * scale),
        }
    }

    pub(crate) fn reach(&self) -> Num {
        Num(self.hull.reach(point(self.size)))
    }

    /// How far it reaches up and down from its middle under a turn.
    pub(crate) fn height(&self, turn: Rot3) -> [Num; 2] {
        // One row of the turn is enough to know every corner's height.
        let up = turn.inverse().rotate(Vec3::UP);
        let up = Vector3::new(
            (up.x * self.size.x).0,
            (up.y * self.size.y).0,
            (up.z * self.size.z).0,
        );
        let heights = self.hull.corners().iter().map(|corner| Num(corner.dot(up)));
        heights.fold([Num::ZERO; 2], |[low, high], at| {
            [low.min(at), high.max(at)]
        })
    }
}

impl fmt::Debug for HullPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "hull of {} corners sized {:?}",
            self.hull.corners().len(),
            self.size
        )
    }
}

impl Data for HullPart {
    const SCHEMA: &'static str = "thrum::space3d::HullPart(u64, Vec3)";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[Vec3::SCHEMA_ID]);
    const MAX_ENCODED_BYTES: usize = 8 + Vec3::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        self.hull == other.hull && self.size.same_encoding(&other.size)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.hull.id().write(writer);
        self.size.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let hull = crate::scenery::hull(u64::read(reader)?).ok_or(InvalidData)?;
        let size = Vec3::read(reader)?;
        Ok(Self { hull, size })
    }
}
