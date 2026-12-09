//! Octahedral crown view table parsed from FOREST-ASSETS `crown-views.json`.

use std::fmt;

use glam::Vec3;

/// Maximum number of octahedral views supported in one crown table uniform.
pub const MAX_CROWN_VIEWS: usize = 18;

/// One orthographic capture tile in a crown's octahedral atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrownView {
    /// Unit vector from crown pivot to capture eye, in mesh-local space.
    pub direction: [f32; 3],
    /// Unit camera-right vector in mesh-local space.
    pub right: [f32; 3],
    /// Unit camera-up vector in mesh-local space.
    pub up: [f32; 3],
    /// Orthographic capture `[width_m, height_m]` centred on `pivot_m`.
    pub extent_m: [f32; 2],
    /// `[near_m, far_m]` offsets from `pivot_m` along the eye-to-crown direction (`-direction`).
    pub depth_m: [f32; 2],
    /// Interior tile rectangle `[x, y, width, height]` in atlas pixels (origin top-left).
    pub tile: [u32; 4],
}

/// Complete octahedral view table for one crown species.
#[derive(Clone, Debug, PartialEq)]
pub struct CrownViewTable {
    /// Common crown pivot in mesh-local metres.
    pub pivot_m: [f32; 3],
    /// Full atlas texture dimensions `[width_px, height_px]`.
    pub atlas_extent_px: [u32; 2],
    /// Capture views (18 for the subdivided octahedron).
    pub views: Vec<CrownView>,
    /// Oriented octahedral triangles indexing into `views` (32 faces).
    pub triangles: Vec<[u32; 3]>,
}

/// Error returned when parsing or validating a `crown-views.json` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrownViewTableError {
    /// JSON decoding failed.
    Json(String),
    /// The named crown key was absent from the table.
    MissingCrown(String),
    /// The table violated view count, triangle index or atlas bounds invariants.
    Invalid(&'static str),
}

impl fmt::Display for CrownViewTableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(msg) => write!(f, "invalid crown-views JSON: {msg}"),
            Self::MissingCrown(name) => write!(f, "crown '{name}' missing from crown-views table"),
            Self::Invalid(reason) => write!(f, "invalid crown-views table: {reason}"),
        }
    }
}

impl std::error::Error for CrownViewTableError {}

impl CrownViewTable {
    /// Validate and construct a crown's octahedral view table.
    ///
    /// # Errors
    /// Returns [`CrownViewTableError`] if view counts, atlas bounds, extents or triangle indices
    /// are invalid.
    pub fn new(
        pivot_m: [f32; 3],
        atlas_extent_px: [u32; 2],
        views: Vec<CrownView>,
        triangles: Vec<[u32; 3]>,
    ) -> Result<Self, CrownViewTableError> {
        if views.is_empty() || views.len() > MAX_CROWN_VIEWS || triangles.is_empty() {
            return Err(CrownViewTableError::Invalid(
                "unexpected view or triangle count",
            ));
        }
        let [aw, ah] = atlas_extent_px;
        if aw == 0 || ah == 0 {
            return Err(CrownViewTableError::Invalid("zero atlas extent"));
        }
        for v in &views {
            let [x, y, w, h] = v.tile;
            if w == 0 || h == 0 || x.saturating_add(w) > aw || y.saturating_add(h) > ah {
                return Err(CrownViewTableError::Invalid("tile outside atlas extent"));
            }
            if v.extent_m[0] <= 0.0 || v.extent_m[1] <= 0.0 {
                return Err(CrownViewTableError::Invalid("nonpositive capture extent"));
            }
        }
        let view_count = u32::try_from(views.len()).unwrap_or(0);
        for tri in &triangles {
            if tri.iter().any(|&idx| idx >= view_count) {
                return Err(CrownViewTableError::Invalid("triangle index out of range"));
            }
        }
        Ok(Self {
            pivot_m,
            atlas_extent_px,
            views,
            triangles,
        })
    }

    /// Conservative crown half-extent in mesh-local metres (for billboard sizing and bounds).
    #[must_use]
    pub fn max_half_extent_m(&self) -> f32 {
        self.views
            .iter()
            .fold(0.0_f32, |acc, v| acc.max(v.extent_m[0]).max(v.extent_m[1]))
            * 0.5
    }

    /// Reference crown height in mesh-local metres (side-view vertical extent).
    #[must_use]
    pub fn crown_height_m(&self) -> f32 {
        self.views
            .iter()
            .fold(0.0_f32, |acc, v| acc.max(v.extent_m[1]))
    }

    /// Select the octahedral triangle containing the mesh-local unit direction `local_dir`
    /// (from pivot toward the eye or Sun) and return `(view_indices, barycentric_weights)`.
    ///
    /// Weights are nonnegative and sum to 1.0, and transition continuously across every octahedral
    /// edge and seam.
    #[must_use]
    pub fn select_triangle(&self, local_dir: [f32; 3]) -> ([u32; 3], [f32; 3]) {
        let dir = Vec3::from_array(local_dir).normalize_or_zero();
        if dir.length_squared() < 1e-8 {
            return ([0, 0, 0], [1.0, 0.0, 0.0]);
        }

        let mut best_tri = self.triangles[0];
        let mut best_weights = [1.0_f32, 0.0, 0.0];
        let mut best_score = f32::NEG_INFINITY;

        for &tri in &self.triangles {
            let a = Vec3::from_array(self.views[tri[0] as usize].direction);
            let b = Vec3::from_array(self.views[tri[1] as usize].direction);
            let c = Vec3::from_array(self.views[tri[2] as usize].direction);

            // Intersect ray t * dir (t > 0) with triangle (a, b, c) via signed tetrahedral volumes.
            // A point inside the spherical triangle has all three sub-volumes with the same sign
            // as det(a, b, c).
            let det = a.dot(b.cross(c));
            if det.abs() < 1e-8 {
                continue;
            }
            let sign = det.signum();
            let u = dir.dot(b.cross(c)) * sign;
            let v = a.dot(dir.cross(c)) * sign;
            let w = a.dot(b.cross(dir)) * sign;
            let sum = u + v + w;
            if sum <= 1e-8 {
                continue;
            }
            let inv = 1.0 / sum;
            let wu = u * inv;
            let wv = v * inv;
            let ww = w * inv;
            let min_w = wu.min(wv).min(ww);
            if min_w >= -1e-5 {
                let c0 = wu.max(0.0);
                let c1 = wv.max(0.0);
                let c2 = ww.max(0.0);
                let csum = (c0 + c1 + c2).max(1e-8);
                return (tri, [c0 / csum, c1 / csum, c2 / csum]);
            }
            if min_w > best_score {
                best_score = min_w;
                best_tri = tri;
                let c0 = wu.max(0.0);
                let c1 = wv.max(0.0);
                let c2 = ww.max(0.0);
                let csum = (c0 + c1 + c2).max(1e-8);
                best_weights = [c0 / csum, c1 / csum, c2 / csum];
            }
        }

        (best_tri, best_weights)
    }

    /// Decode a covered texel `(px, py)` in a given view into its mesh-local 3D surface position
    /// using the recorded basis, extent and depth range.
    #[must_use]
    pub fn decode_surface_point(&self, view_index: usize, px: f32, py: f32, norm_depth: f32) -> [f32; 3] {
        let view = self.views[view_index];
        let u = (px + 0.5 - view.tile[0] as f32) / view.tile[2] as f32;
        let v = (py + 0.5 - view.tile[1] as f32) / view.tile[3] as f32;
        let pivot = Vec3::from_array(self.pivot_m);
        let right = Vec3::from_array(view.right);
        let up = Vec3::from_array(view.up);
        let dir = Vec3::from_array(view.direction);
        let depth_offset = view.depth_m[0] + (view.depth_m[1] - view.depth_m[0]) * norm_depth;
        // depth_m is measured along eye-to-crown (-dir).
        (pivot
            + right * ((u - 0.5) * view.extent_m[0])
            + up * ((0.5 - v) * view.extent_m[1])
            - dir * depth_offset)
            .to_array()
    }
}

/// Select an octahedral triangle for a world-space direction given the instance's yaw in degrees.
#[must_use]
pub fn select_octahedral_triangle(
    table: &CrownViewTable,
    world_dir: [f32; 3],
    yaw_degrees: f32,
) -> ([u32; 3], [f32; 3]) {
    // MeshPlacement::yaw_degrees rotates by -yaw_degrees around +Y; inverse rotates by +yaw_degrees.
    let (sin, cos) = yaw_degrees.to_radians().sin_cos();
    let local_dir = [
        cos * world_dir[0] + sin * world_dir[2],
        world_dir[1],
        -sin * world_dir[0] + cos * world_dir[2],
    ];
    table.select_triangle(local_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn octahedron_table() -> CrownViewTable {
        // 6 axis-aligned directions forming a unit octahedron (8 faces).
        let dirs = [
            ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
            ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ];
        let views = dirs
            .into_iter()
            .enumerate()
            .map(|(i, (direction, right, up))| CrownView {
                direction,
                right,
                up,
                extent_m: [5.0, 10.0],
                depth_m: [-3.0, 3.0],
                tile: [(i as u32) * 64, 0, 64, 64],
            })
            .collect();
        let triangles = vec![
            [0, 2, 4],
            [4, 2, 1],
            [1, 2, 5],
            [5, 2, 0],
            [4, 3, 0],
            [1, 3, 4],
            [5, 3, 1],
            [0, 3, 5],
        ];
        CrownViewTable {
            pivot_m: [0.0, 5.0, 0.0],
            atlas_extent_px: [384, 64],
            views,
            triangles,
        }
    }

    #[test]
    fn selects_every_direction_smoothly_across_octahedral_seams() {
        let table = octahedron_table();
        for (idx, view) in table.views.iter().enumerate() {
            let (tri, weights) = table.select_triangle(view.direction);
            let pos = tri
                .iter()
                .position(|&v| v as usize == idx)
                .expect("capture direction must appear in its selected triangle");
            assert!((weights[pos] - 1.0).abs() < 1e-4, "view {idx}");
        }

        for phi_step in -3..=3 {
            for theta_step in 0..16 {
                let phi = (phi_step as f32) * 0.45;
                let theta = (theta_step as f32) * (std::f32::consts::TAU / 16.0);
                let dir = [
                    phi.cos() * theta.cos(),
                    phi.sin(),
                    phi.cos() * theta.sin(),
                ];
                let (_, w) = table.select_triangle(dir);
                assert!(w.iter().all(|&x| x >= 0.0 && x.is_finite()));
                assert!((w[0] + w[1] + w[2] - 1.0).abs() < 1e-4);
            }
        }
    }
}
