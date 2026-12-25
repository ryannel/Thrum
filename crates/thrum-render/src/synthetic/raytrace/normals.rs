//! Compact object-space triangle normals for ray hit shading.
//!
//! Each triangle's unit face normal is packed into 32 bits with octahedral
//! encoding matching WGSL `unpack2x16snorm`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// How far a mesh's faces may point one way before it counts as a sheet: one for a plane, none for
/// a closed body, and a fifth for a box without its bottom, which stands on the ground as a solid.
const SHEET_FACING: f32 = 0.25;

/// How far a mesh's faces point one way: the sum of its triangles' areas along their normals beside
/// the plain sum.
#[derive(Default)]
pub(super) struct Facing {
    along: glam::Vec3,
    area: f32,
}

impl Facing {
    /// Count a triangle by the cross product of two of its sides, whose length it answers.
    pub(super) fn add(&mut self, cross: glam::Vec3) -> f32 {
        let area = cross.length();
        self.along += cross;
        self.area += area;
        area
    }

    /// Whether the mesh closes no volume.
    pub(super) fn is_sheet(&self) -> bool {
        self.along.length() > SHEET_FACING * self.area
    }

    /// Whether no face is missing that would show.
    pub(super) fn is_closed(&self) -> bool {
        self.along.length() <= 1e-3 * self.area
    }
}

struct RayNormalsData {
    id: u64,
    packed: Box<[u32]>,
    sheet: bool,
}

/// Object-space triangle normals for one mesh, shared with the scene's hit table.
///
/// Cloning is cheap (`Arc`). Replacing a mesh creates a new `RayNormals` with a
/// distinct identity so the hit table uploads the replacement in the switch frame.
#[derive(Clone)]
pub struct RayNormals(Arc<RayNormalsData>);

impl std::fmt::Debug for RayNormals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RayNormals")
            .field("id", &self.0.id)
            .field("triangles", &self.0.packed.len())
            .finish()
    }
}

impl RayNormals {
    /// Compute packed unit face normals for an indexed triangle mesh.
    ///
    /// Out-of-range indices or degenerate triangles fall back to `+Y`.
    #[must_use]
    pub fn from_triangles(positions: &[[f32; 3]], indices: &[u32]) -> Self {
        let triangles = indices.len() / 3;
        let mut packed = Vec::with_capacity(triangles);
        let mut facing = Facing::default();
        for tri in indices.as_chunks::<3>().0 {
            let normal = positions
                .get(tri[0] as usize)
                .zip(positions.get(tri[1] as usize))
                .zip(positions.get(tri[2] as usize))
                .map_or(glam::Vec3::Y, |((&a, &b), &c)| {
                    let p0 = glam::Vec3::from_array(a);
                    let p1 = glam::Vec3::from_array(b);
                    let p2 = glam::Vec3::from_array(c);
                    let cross = (p1 - p0).cross(p2 - p0);
                    facing.add(cross);
                    cross.normalize_or(glam::Vec3::Y)
                });
            packed.push(pack_oct_normal(normal));
        }
        Self(Arc::new(RayNormalsData {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            packed: packed.into_boxed_slice(),
            sheet: facing.is_sheet(),
        }))
    }

    pub(crate) fn id(&self) -> u64 {
        self.0.id
    }

    /// Whether the mesh closes no volume, as a plane or a stretch of land does not.
    pub(crate) fn is_sheet(&self) -> bool {
        self.0.sheet
    }

    pub(crate) fn packed(&self) -> &[u32] {
        &self.0.packed
    }

    /// Number of triangle normals held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.packed.len()
    }

    /// Whether no triangles are held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.packed.is_empty()
    }
}

fn pack_oct_normal(n: glam::Vec3) -> u32 {
    let l1 = n.x.abs() + n.y.abs() + n.z.abs();
    let mut oct = if l1 > 0.0 {
        glam::Vec2::new(n.x / l1, n.y / l1)
    } else {
        glam::Vec2::ZERO
    };
    if n.z < 0.0 {
        let sign_x = if oct.x >= 0.0 { 1.0 } else { -1.0 };
        let sign_y = if oct.y >= 0.0 { 1.0 } else { -1.0 };
        let x = (1.0 - oct.y.abs()) * sign_x;
        let y = (1.0 - oct.x.abs()) * sign_y;
        oct = glam::Vec2::new(x, y);
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "octahedral coordinates are clamped to [-1, 1] and scaled by 32767 to fit i16"
    )]
    let sx = ((oct.x.clamp(-1.0, 1.0) * 32767.0).round() as i16).cast_unsigned();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "octahedral coordinates are clamped to [-1, 1] and scaled by 32767 to fit i16"
    )]
    let sy = ((oct.y.clamp(-1.0, 1.0) * 32767.0).round() as i16).cast_unsigned();
    u32::from(sx) | (u32::from(sy) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack_oct_normal(packed: u32) -> glam::Vec3 {
        let sx = ((packed & 0xffff) as u16).cast_signed();
        let sy = ((packed >> 16) as u16).cast_signed();
        let ox = (f32::from(sx) / 32767.0).clamp(-1.0, 1.0);
        let oy = (f32::from(sy) / 32767.0).clamp(-1.0, 1.0);
        let mut n = glam::Vec3::new(ox, oy, 1.0 - ox.abs() - oy.abs());
        let t = (-n.z).max(0.0);
        n.x += if n.x >= 0.0 { -t } else { t };
        n.y += if n.y >= 0.0 { -t } else { t };
        n.normalize()
    }

    #[test]
    fn octahedral_normal_round_trips_across_all_octants() {
        let samples = [
            glam::Vec3::X,
            glam::Vec3::NEG_X,
            glam::Vec3::Y,
            glam::Vec3::NEG_Y,
            glam::Vec3::Z,
            glam::Vec3::NEG_Z,
            glam::Vec3::new(0.3, 0.8, 0.5).normalize(),
            glam::Vec3::new(-0.7, 0.2, -0.6).normalize(),
            glam::Vec3::new(-0.4, -0.9, -0.1).normalize(),
            glam::Vec3::new(0.5, -0.5, -0.7).normalize(),
        ];
        for n in samples {
            let decoded = unpack_oct_normal(pack_oct_normal(n));
            assert!(
                decoded.dot(n) > 0.99999,
                "expected {n:?}, got {decoded:?}, dot={}",
                decoded.dot(n)
            );
        }
    }

    #[test]
    fn only_a_mesh_that_closes_no_volume_is_a_sheet() {
        let corners: Vec<[f32; 3]> = (0_u8..8)
            .map(|corner| [0, 1, 2].map(|axis| f32::from(corner >> axis & 1)))
            .collect();
        let cube = [
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4,
            6, 1, 3, 5, 3, 7, 5,
        ];
        assert!(!RayNormals::from_triangles(&corners, &cube).is_sheet());
        // A box without its bottom stands on the ground as a solid does.
        assert!(!RayNormals::from_triangles(&corners, &cube[6..]).is_sheet());
        assert!(RayNormals::from_triangles(&corners, &cube[..6]).is_sheet());
    }

    #[test]
    fn degenerate_triangle_falls_back_to_up() {
        let normals = RayNormals::from_triangles(&[[0.0; 3]; 3], &[0, 1, 2]);
        assert_eq!(normals.len(), 1);
        let decoded = unpack_oct_normal(normals.packed()[0]);
        assert!(decoded.dot(glam::Vec3::Y) > 0.99999);
    }
}
