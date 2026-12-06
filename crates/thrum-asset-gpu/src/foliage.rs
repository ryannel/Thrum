//! Cooked foliage inputs. Meshes and paired UV0 masks are published together.

/// A stable planting with its origin at the root, in world metres.
#[derive(Clone, Copy, Debug)]
pub struct FoliageInstance {
    /// Stable identity used for the wind phase, independent of placement order.
    pub id: u64,
    /// Root position in world metres.
    pub root: [f32; 3],
    /// Positive uniform scale.
    pub scale: f32,
    /// Clockwise turn about vertical, seen from above.
    pub yaw_degrees: f32,
}

/// One material and representation shared by the plants in a cooked mesh placement.
/// Callers group these by spatial cell when a stand spans a large area.
#[derive(Clone, Debug)]
pub struct FoliageBatch {
    /// Manifest name of the paired linear texture. At UV0, R is stem motion and G is tip motion.
    pub wind_mask: String,
    /// Fixture's held crosswind along world X and Z in metres per second (maximum 12 m/s).
    pub wind: [f32; 2],
    /// Reject alpha below 0.5 in both colour and Sun depth.
    pub cutout: bool,
    /// Rooted plants sharing the mesh, material and wind mask.
    pub instances: Vec<FoliageInstance>,
}

impl FoliageInstance {
    pub(crate) fn placement(self) -> crate::MeshPlacement {
        crate::MeshPlacement::new("", "")
            .scale(self.scale)
            .yaw_degrees(self.yaw_degrees)
            .at(self.root)
    }
}

/// Foliage work actually submitted in the main view and Sun depth.
#[derive(Clone, Copy, Debug, Default)]
pub struct FoliageDraws {
    /// Instanced draw calls submitted to the main opaque pass.
    pub forward: usize,
    /// Of the main-view calls, the ones using alpha-tested cutouts.
    pub cutout: usize,
    /// Plants in those visible cells (some plants may be clipped by the GPU).
    pub instances: u64,
    /// Indexed triangles submitted by those calls, before clipping.
    pub triangles: u64,
    /// Instanced draw calls summed over all rendered Sun depth passes.
    pub sun: usize,
}

/// Rasterized sample counts from a diagnostic forward replay without depth rejection.
#[derive(Clone, Copy, Debug, Default)]
pub struct FoliageCoverage {
    /// Captured render viewport in pixels.
    pub extent: [u32; 2],
    /// Number of projected candidates, including the empty parts of cutout cards.
    pub candidate_fragments: u64,
    /// Candidates surviving the same alpha test as the shading pass.
    pub covered_fragments: u64,
    /// Unique pixels touched by one or more surviving samples.
    pub covered_pixels: u64,
}
