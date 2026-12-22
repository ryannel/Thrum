//! Snapshot-backed geometry, per-mesh BLASes, instance TLAS, and ray/visibility queries.
//!
//! All geometry is loaded exclusively from an immutable bake snapshot (cooked [`MeshProduct`]
//! blobs or inline mesh descriptions) so tracing never depends on frame residency or live
//! rendering state. Occluders outside lightmap charts and outside the camera view participate
//! identically in both closest-hit and segment-visibility queries.

use std::collections::BTreeMap;

use glam::{DMat3, DMat4, DVec3};
use serde::{Deserialize, Serialize};
use thrum_asset::{MeshProduct, ProductBytes};

use crate::BakeError;
use crate::eligibility::SceneLightingDecl;

/// Current schema version for serialized [`BakeSceneSpec`] payloads.
pub const BAKE_SCENE_SCHEMA_VERSION: u32 = 1;

/// Material parameters read from the snapshot during offline diffuse light transport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakeMaterial {
    /// Stable material identifier referenced by instances.
    pub id: String,
    /// Linear RGB diffuse reflectance (albedo), clamped to `[0.0, 1.0]` during transport.
    pub diffuse_albedo: [f32; 3],
    /// Linear RGB emitted radiance (`W / (sr * m^2)`); zero for non-emissive surfaces.
    pub emissive: [f32; 3],
}

impl BakeMaterial {
    /// Create a non-emissive diffuse material.
    pub fn diffuse(id: impl Into<String>, diffuse_albedo: [f32; 3]) -> Self {
        Self {
            id: id.into(),
            diffuse_albedo,
            emissive: [0.0; 3],
        }
    }

    /// Create an emissive panel/surface material.
    pub fn emissive(id: impl Into<String>, diffuse_albedo: [f32; 3], emissive: [f32; 3]) -> Self {
        Self {
            id: id.into(),
            diffuse_albedo,
            emissive,
        }
    }
}

/// Source of triangle geometry for one distinct mesh in a bake snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BakeMeshSource {
    /// Cooked `THRMMESH` product stored as a blob in `snapshot.files[logical_path]`.
    CookedBlob {
        /// Logical path inside the snapshot's `files` map.
        logical_path: String,
    },
    /// Inline triangle mesh stored directly in the scene spec (for lightweight scenes and tests).
    Inline {
        /// Object-space vertex positions in metres.
        positions: Vec<[f32; 3]>,
        /// Object-space vertex normals (unit length).
        normals: Vec<[f32; 3]>,
        /// Original material texture coordinates (`TEXCOORD_0`), never rewritten by lightmap UVs.
        uvs: Vec<[f32; 2]>,
        /// Triangle indices (length must be a non-zero multiple of 3).
        indices: Vec<u32>,
    },
}

/// One distinct mesh definition in the bake snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakeMeshSpec {
    /// Stable mesh identifier referenced by instances.
    pub id: String,
    /// Where the mesh's triangle data lives in the snapshot.
    pub source: BakeMeshSource,
}

/// One transformed mesh instance in the bake snapshot.
///
/// Includes both chart-bearing lightmap receivers and off-screen/uncharted occluders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakeInstanceSpec {
    /// Stable instance identifier (matches `LightmapLayout` instance IDs when laid out).
    pub id: String,
    /// Identifier of a [`BakeMeshSpec`] in the snapshot.
    pub mesh_id: String,
    /// Identifier of a [`BakeMaterial`] in the snapshot.
    pub material_id: String,
    /// World transform, column-major 4×4 matrix.
    pub transform: [f64; 16],
    /// Optional light source ID when this instance acts as an emissive surface source.
    #[serde(default)]
    pub emissive_source_id: Option<String>,
    /// Whether this instance blocks shadow/visibility and bounce rays (defaults to `true`).
    #[serde(default = "default_true")]
    pub casts_shadow: bool,
}

fn default_true() -> bool {
    true
}

/// Analytical light source specification stored in a bake snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BakeLampKind {
    /// Isotropic point lamp (`intensity` in linear RGB `W / sr`).
    Point {
        /// World-space lamp position in metres.
        position: [f64; 3],
        /// Linear RGB radiant intensity (`W / sr`).
        intensity: [f32; 3],
        /// Small sampling radius in metres for soft point-lamp evaluation (0 for ideal point).
        #[serde(default)]
        radius: f64,
    },
}

/// One analytical lamp in the bake snapshot, bound to its source identity in [`SceneLightingDecl`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakeLampSpec {
    /// Source identifier matching [`crate::LightSourceDecl::id`].
    pub source_id: String,
    /// Lamp geometry and emission parameters.
    pub kind: BakeLampKind,
}

/// Settings governing directional lightmap baking for a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightmapBakeSettings {
    /// Number of path samples traced per covered texel. Texels near a chart edge trace four times as many.
    pub samples_per_texel: u32,
    /// Maximum number of diffuse bounce segments after the receiver point.
    pub max_bounces: u32,
    /// Whether to apply chart-isolated denoising before dilation and mip filtering.
    pub denoise: bool,
    /// Deterministic RNG seed folded into per-texel sampling.
    pub seed: u64,
}

impl Default for LightmapBakeSettings {
    fn default() -> Self {
        Self {
            samples_per_texel: 1024,
            max_bounces: 3,
            denoise: true,
            seed: 0,
        }
    }
}

/// Complete serializable scene description stored in `SceneInput::metadata_bytes` for lightmap bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakeSceneSpec {
    /// Schema version (must equal [`BAKE_SCENE_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Logical scene identifier.
    pub scene_id: String,
    /// Materials referenced by instances.
    pub materials: Vec<BakeMaterial>,
    /// Distinct mesh definitions referenced by instances.
    pub meshes: Vec<BakeMeshSpec>,
    /// All scene instances (receivers, emissive panels, and uncharted/off-view occluders).
    pub instances: Vec<BakeInstanceSpec>,
    /// Analytical lamps in the scene.
    pub lamps: Vec<BakeLampSpec>,
    /// Explicit WP2 eligibility declarations for receivers, sources, and transport paths.
    pub lighting_decl: SceneLightingDecl,
    /// Optional logical path in `snapshot.files` to the `THRLML01` lightmap layout product.
    pub lightmap_layout_blob: Option<String>,
    /// Baking settings (sample count, bounce depth, denoising, seed).
    pub bake_settings: LightmapBakeSettings,
}

impl BakeSceneSpec {
    /// Encode this scene spec deterministically as JSON bytes for [`crate::SceneInput::with_metadata`].
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] if encoding fails.
    pub fn to_metadata_bytes(&self) -> Result<Vec<u8>, BakeError> {
        serde_json::to_vec(self).map_err(BakeError::from)
    }

    /// Decode a scene spec from snapshot metadata bytes.
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] or [`BakeError::InvalidInput`] on schema mismatch.
    pub fn from_metadata_bytes(bytes: &[u8]) -> Result<Self, BakeError> {
        let spec: Self = serde_json::from_slice(bytes)?;
        if spec.schema_version != BAKE_SCENE_SCHEMA_VERSION {
            return Err(BakeError::InvalidInput(
                "unsupported bake scene schema_version",
            ));
        }
        Ok(spec)
    }
}

/// Ray in world space (or object space during BLAS traversal).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Ray origin.
    pub origin: DVec3,
    /// Ray direction (unit length for world rays; may be non-unit in local space).
    pub dir: DVec3,
    /// Minimum parametric hit distance.
    pub t_min: f64,
    /// Maximum parametric hit distance.
    pub t_max: f64,
}

impl Ray {
    /// Construct a ray with normalized direction.
    #[must_use]
    pub fn new(origin: DVec3, dir: DVec3, t_min: f64, t_max: f64) -> Self {
        Self {
            origin,
            dir: dir.normalize_or(DVec3::Z),
            t_min,
            t_max,
        }
    }
}

/// Which face of a triangle a ray intersected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitFace {
    /// Ray hit the front (counter-clockwise outward normal) side of the triangle.
    Front,
    /// Ray hit the back side of the triangle.
    Back,
}

/// Detailed closest-hit record returned by [`SnapshotGeometry::closest_hit`].
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotHit {
    /// Parametric distance along the input ray.
    pub t: f64,
    /// Index into [`SnapshotGeometry::instances`].
    pub instance_index: usize,
    /// Persistent instance identifier.
    pub instance_id: String,
    /// Triangle index within the instance's mesh.
    pub triangle_index: u32,
    /// Whether the ray hit the front or back face of the triangle.
    pub face: HitFace,
    /// Barycentric coordinates `[u, v]` for vertices `(v1, v2)`, with `w = 1 - u - v` for `v0`.
    pub barycentric: [f64; 2],
    /// World-space intersection point.
    pub world_position: DVec3,
    /// Outward world-space geometric normal of the triangle (unit length).
    pub geometric_normal: DVec3,
    /// Interpolated outward world-space shading normal (unit length).
    pub shading_normal: DVec3,
    /// Index into [`SnapshotGeometry::materials`].
    pub material_index: usize,
    /// Material identifier of the hit instance.
    pub material_id: String,
    /// Interpolated original material UV (`TEXCOORD_0`) from the mesh.
    pub material_uv: [f32; 2],
}

impl SnapshotHit {
    /// Geometric normal oriented toward the incoming ray.
    #[must_use]
    pub fn facing_geometric_normal(&self) -> DVec3 {
        match self.face {
            HitFace::Front => self.geometric_normal,
            HitFace::Back => -self.geometric_normal,
        }
    }

    /// Shading normal oriented toward the incoming ray.
    #[must_use]
    pub fn facing_shading_normal(&self) -> DVec3 {
        match self.face {
            HitFace::Front => self.shading_normal,
            HitFace::Back => -self.shading_normal,
        }
    }
}

/// The geometric part of a closest hit, which borrows and allocates nothing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceHit {
    pub(crate) t: f64,
    pub(crate) instance_index: usize,
    pub(crate) triangle_index: u32,
    pub(crate) barycentric: [f64; 2],
    pub(crate) face: HitFace,
    pub(crate) world_position: DVec3,
    pub(crate) geometric_normal: DVec3,
}

/// Reusable traversal scratch buffers shared across rays and tracing chunks.
#[derive(Clone, Debug, Default)]
pub struct TraceScratch {
    tlas_stack: Vec<u32>,
    blas_stack: Vec<u32>,
    rays_traced: u64,
}

impl TraceScratch {
    /// Allocate traversal stacks with standard depth capacity.
    #[must_use]
    pub fn new() -> Self {
        Self {
            tlas_stack: Vec::with_capacity(64),
            blas_stack: Vec::with_capacity(64),
            rays_traced: 0,
        }
    }

    /// Number of ray queries executed through this scratch buffer.
    #[must_use]
    pub fn rays_traced(&self) -> u64 {
        self.rays_traced
    }
}

#[derive(Clone, Copy, Debug)]
struct Aabb {
    min: DVec3,
    max: DVec3,
}

impl Aabb {
    fn empty() -> Self {
        Self {
            min: DVec3::splat(f64::INFINITY),
            max: DVec3::splat(f64::NEG_INFINITY),
        }
    }

    fn expand_point(&mut self, p: DVec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    fn expand_aabb(&mut self, other: Self) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    fn centroid(self) -> DVec3 {
        (self.min + self.max) * 0.5
    }

    fn extent(self) -> DVec3 {
        self.max - self.min
    }

    fn intersect(&self, origin: DVec3, inv_dir: DVec3, t_min: f64, t_max: f64) -> Option<f64> {
        let t1 = (self.min - origin) * inv_dir;
        let t2 = (self.max - origin) * inv_dir;
        let t_near = t1.min(t2);
        let t_far = t1.max(t2);
        let enter = t_near.x.max(t_near.y).max(t_near.z).max(t_min);
        let exit = t_far.x.min(t_far.y).min(t_far.z).min(t_max);
        (enter <= exit).then_some(enter)
    }
}

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    bounds: Aabb,
    /// For internal nodes (`count == 0`): left child index.
    /// For leaf nodes (`count > 0`): first index in the primitive index array.
    left_or_first: u32,
    /// For internal nodes (`count == 0`): right child index.
    right: u32,
    /// Number of primitives in this leaf (`0` marks an internal node).
    count: u32,
}

const TRIANGLES_PER_LEAF: usize = 4;
/// Testing an instance means transforming the ray, so each one is worth its own bounds test.
const INSTANCES_PER_LEAF: usize = 1;

fn build_bvh(prim_bounds: &[Aabb], leaf_limit: usize) -> (Vec<BvhNode>, Vec<u32>) {
    if prim_bounds.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut indices: Vec<u32> = (0..prim_bounds.len())
        .map(|i| u32::try_from(i).expect("primitive count fits u32"))
        .collect();
    let mut nodes = Vec::with_capacity(prim_bounds.len() * 2);
    build_bvh_recursive(
        prim_bounds,
        leaf_limit,
        &mut indices,
        0,
        prim_bounds.len(),
        &mut nodes,
    );
    (nodes, indices)
}

fn build_bvh_recursive(
    prim_bounds: &[Aabb],
    leaf_limit: usize,
    indices: &mut [u32],
    start: usize,
    end: usize,
    nodes: &mut Vec<BvhNode>,
) -> u32 {
    let node_idx = u32::try_from(nodes.len()).expect("BVH node count fits u32");
    let mut bounds = Aabb::empty();
    let mut centroid_bounds = Aabb::empty();
    for &prim in &indices[start..end] {
        let b = prim_bounds[prim as usize];
        bounds.expand_aabb(b);
        centroid_bounds.expand_point(b.centroid());
    }
    let count = end - start;
    if count <= leaf_limit {
        nodes.push(BvhNode {
            bounds,
            left_or_first: u32::try_from(start).expect("start fits u32"),
            right: 0,
            count: u32::try_from(count).expect("count fits u32"),
        });
        return node_idx;
    }

    let extent = centroid_bounds.extent();
    let axis = if extent.y > extent.x && extent.y >= extent.z {
        1
    } else if extent.z > extent.x && extent.z > extent.y {
        2
    } else {
        0
    };
    let mid_coord = centroid_bounds.centroid()[axis];

    let mut mid = start;
    for i in start..end {
        if prim_bounds[indices[i] as usize].centroid()[axis] < mid_coord {
            indices.swap(i, mid);
            mid += 1;
        }
    }
    if mid == start || mid == end {
        mid = start + count / 2;
        indices[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            let ca = prim_bounds[a as usize].centroid()[axis];
            let cb = prim_bounds[b as usize].centroid()[axis];
            ca.total_cmp(&cb)
        });
    }

    // Reserve this internal node slot before pushing its children.
    nodes.push(BvhNode {
        bounds,
        left_or_first: 0,
        right: 0,
        count: 0,
    });
    let left = build_bvh_recursive(prim_bounds, leaf_limit, indices, start, mid, nodes);
    let right = build_bvh_recursive(prim_bounds, leaf_limit, indices, mid, end, nodes);
    nodes[node_idx as usize].left_or_first = left;
    nodes[node_idx as usize].right = right;
    node_idx
}

/// Bottom-level acceleration structure (BLAS) built once per distinct mesh in object space.
#[derive(Clone, Debug)]
pub struct MeshBlas {
    /// Mesh identifier.
    pub id: String,
    positions: Vec<DVec3>,
    normals: Vec<DVec3>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
    nodes: Vec<BvhNode>,
    tri_indices: Vec<u32>,
    bounds: Aabb,
}

impl MeshBlas {
    /// Number of triangles in this mesh.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Number of BVH nodes built for this mesh.
    #[must_use]
    pub fn bvh_node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Object-space vertex positions of triangle `triangle_index`.
    #[must_use]
    pub fn triangle_positions(&self, triangle_index: usize) -> [DVec3; 3] {
        let [i0, i1, i2] = self.triangles[triangle_index];
        [
            self.positions[i0 as usize],
            self.positions[i1 as usize],
            self.positions[i2 as usize],
        ]
    }

    /// Object-space vertex normals of triangle `triangle_index`.
    #[must_use]
    pub fn triangle_normals(&self, triangle_index: usize) -> [DVec3; 3] {
        let [i0, i1, i2] = self.triangles[triangle_index];
        [
            self.normals[i0 as usize],
            self.normals[i1 as usize],
            self.normals[i2 as usize],
        ]
    }

    /// Original material UVs of triangle `triangle_index`.
    #[must_use]
    pub fn triangle_uvs(&self, triangle_index: usize) -> [[f32; 2]; 3] {
        let [i0, i1, i2] = self.triangles[triangle_index];
        [
            self.uvs[i0 as usize],
            self.uvs[i1 as usize],
            self.uvs[i2 as usize],
        ]
    }

    fn from_raw(
        id: String,
        positions: Vec<DVec3>,
        normals: Vec<DVec3>,
        uvs: Vec<[f32; 2]>,
        indices: &[u32],
    ) -> Result<Self, BakeError> {
        if positions.is_empty()
            || positions.len() != normals.len()
            || positions.len() != uvs.len()
            || indices.is_empty()
            || !indices.len().is_multiple_of(3)
        {
            return Err(BakeError::InvalidInput(
                "mesh has empty or inconsistent vertex/index buffers",
            ));
        }
        let vcount = positions.len();
        let mut triangles = Vec::with_capacity(indices.len() / 3);
        let mut prim_bounds = Vec::with_capacity(indices.len() / 3);
        let mut bounds = Aabb::empty();
        for &[i0, i1, i2] in indices.as_chunks::<3>().0 {
            if i0 as usize >= vcount || i1 as usize >= vcount || i2 as usize >= vcount {
                return Err(BakeError::InvalidInput("mesh triangle index out of range"));
            }
            let mut b = Aabb::empty();
            b.expand_point(positions[i0 as usize]);
            b.expand_point(positions[i1 as usize]);
            b.expand_point(positions[i2 as usize]);
            bounds.expand_aabb(b);
            prim_bounds.push(b);
            triangles.push([i0, i1, i2]);
        }
        let (nodes, tri_indices) = build_bvh(&prim_bounds, TRIANGLES_PER_LEAF);
        Ok(Self {
            id,
            positions,
            normals,
            uvs,
            triangles,
            nodes,
            tri_indices,
            bounds,
        })
    }

    fn from_cooked(id: String, bytes: &[u8]) -> Result<Self, BakeError> {
        let product = MeshProduct::open(ProductBytes::copy_from(bytes))
            .map_err(|_| BakeError::InvalidInput("malformed cooked mesh blob in snapshot"))?;
        product
            .validate_references()
            .map_err(|_| BakeError::InvalidInput("invalid cooked mesh references in snapshot"))?;
        let positions: Vec<DVec3> = product
            .positions()
            .iter()
            .map(|p| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
            .collect();
        let attrs = product.attributes();
        let normals: Vec<DVec3> = attrs
            .iter()
            .map(|a| decode_octahedral(a.normal_oct))
            .collect();
        let uvs: Vec<[f32; 2]> = attrs.iter().map(|a| a.uv).collect();
        Self::from_raw(id, positions, normals, uvs, product.indices())
    }
}

/// One resolved instance inside [`SnapshotGeometry`].
#[derive(Clone, Debug)]
pub struct SnapshotInstance {
    /// Persistent instance identifier.
    pub id: String,
    /// Index into [`SnapshotGeometry::meshes`].
    pub mesh_index: usize,
    /// Index into [`SnapshotGeometry::materials`].
    pub material_index: usize,
    /// Optional emissive source identity.
    pub emissive_source_id: Option<String>,
    /// Whether this instance participates in shadow/visibility rays.
    pub casts_shadow: bool,
    /// Object-to-world transform.
    pub world_from_local: DMat4,
    /// World-to-object transform.
    pub local_from_world: DMat4,
    /// Inverse-transpose of the upper 3×3 transform for normals.
    pub normal_matrix: DMat3,
    /// True when the transform has negative determinant (mirrors triangle winding).
    pub flips_winding: bool,
    bounds: Aabb,
}

/// Complete snapshot geometry with per-mesh BLASes and a top-level instance BVH (TLAS).
#[derive(Clone, Debug)]
pub struct SnapshotGeometry {
    meshes: Vec<MeshBlas>,
    materials: Vec<BakeMaterial>,
    instances: Vec<SnapshotInstance>,
    tlas_nodes: Vec<BvhNode>,
    tlas_indices: Vec<u32>,
}

impl SnapshotGeometry {
    /// Build per-mesh BLASes and the instance TLAS from a decoded [`BakeSceneSpec`] and the
    /// verified snapshot blob map.
    ///
    /// Fails if any referenced mesh, cooked mesh blob, or material is missing or malformed, or if
    /// any instance transform is non-invertible.
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] on missing or corrupt snapshot geometry.
    pub fn build(
        spec: &BakeSceneSpec,
        snapshot_blobs: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Self, BakeError> {
        let mut material_map: BTreeMap<&str, usize> = BTreeMap::new();
        for (idx, mat) in spec.materials.iter().enumerate() {
            if material_map.insert(mat.id.as_str(), idx).is_some() {
                return Err(BakeError::InvalidInput("duplicate material id in snapshot"));
            }
        }

        let mut meshes = Vec::with_capacity(spec.meshes.len());
        let mut mesh_map: BTreeMap<&str, usize> = BTreeMap::new();
        for mesh_spec in &spec.meshes {
            if mesh_map.contains_key(mesh_spec.id.as_str()) {
                return Err(BakeError::InvalidInput("duplicate mesh id in snapshot"));
            }
            let blas = match &mesh_spec.source {
                BakeMeshSource::CookedBlob { logical_path } => {
                    let bytes = snapshot_blobs
                        .get(logical_path)
                        .ok_or(BakeError::InvalidInput(
                            "missing cooked mesh blob in snapshot",
                        ))?;
                    MeshBlas::from_cooked(mesh_spec.id.clone(), bytes)?
                }
                BakeMeshSource::Inline {
                    positions,
                    normals,
                    uvs,
                    indices,
                } => {
                    let pos = positions
                        .iter()
                        .map(|p| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
                        .collect();
                    let norm = normals
                        .iter()
                        .map(|n| {
                            DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]))
                                .normalize_or(DVec3::Y)
                        })
                        .collect();
                    MeshBlas::from_raw(mesh_spec.id.clone(), pos, norm, uvs.clone(), indices)?
                }
            };
            let idx = meshes.len();
            meshes.push(blas);
            mesh_map.insert(mesh_spec.id.as_str(), idx);
        }

        let mut instances = Vec::with_capacity(spec.instances.len());
        let mut tlas_bounds = Vec::with_capacity(spec.instances.len());
        for inst in &spec.instances {
            let &mesh_index =
                mesh_map
                    .get(inst.mesh_id.as_str())
                    .ok_or(BakeError::InvalidInput(
                        "instance references missing mesh geometry in snapshot",
                    ))?;
            let &material_index =
                material_map
                    .get(inst.material_id.as_str())
                    .ok_or(BakeError::InvalidInput(
                        "instance references missing material in snapshot",
                    ))?;
            if !inst.transform.iter().all(|v| v.is_finite()) {
                return Err(BakeError::InvalidInput("non-finite instance transform"));
            }
            let world_from_local = DMat4::from_cols_array(&inst.transform);
            let det = world_from_local.determinant();
            if det.abs() < 1e-12 {
                return Err(BakeError::InvalidInput("singular instance transform"));
            }
            let local_from_world = world_from_local.inverse();
            let normal_matrix = DMat3::from_mat4(local_from_world).transpose();
            let bounds = transform_aabb(meshes[mesh_index].bounds, world_from_local);
            tlas_bounds.push(bounds);
            instances.push(SnapshotInstance {
                id: inst.id.clone(),
                mesh_index,
                material_index,
                emissive_source_id: inst.emissive_source_id.clone(),
                casts_shadow: inst.casts_shadow,
                world_from_local,
                local_from_world,
                normal_matrix,
                flips_winding: det < 0.0,
                bounds,
            });
        }

        let (tlas_nodes, tlas_indices) = build_bvh(&tlas_bounds, INSTANCES_PER_LEAF);
        Ok(Self {
            meshes,
            materials: spec.materials.clone(),
            instances,
            tlas_nodes,
            tlas_indices,
        })
    }

    /// Distinct per-mesh BLASes.
    #[must_use]
    pub fn meshes(&self) -> &[MeshBlas] {
        &self.meshes
    }

    /// Snapshot materials.
    #[must_use]
    pub fn materials(&self) -> &[BakeMaterial] {
        &self.materials
    }

    /// Resolved scene instances.
    #[must_use]
    pub fn instances(&self) -> &[SnapshotInstance] {
        &self.instances
    }

    /// Number of nodes in the top-level instance BVH.
    #[must_use]
    pub fn tlas_node_count(&self) -> usize {
        self.tlas_nodes.len()
    }

    /// Find the closest ray intersection across all instances in the snapshot.
    #[must_use]
    pub fn closest_hit(&self, ray: Ray, scratch: &mut TraceScratch) -> Option<SnapshotHit> {
        let SurfaceHit {
            t,
            instance_index,
            triangle_index,
            barycentric: [u, v],
            face,
            world_position,
            geometric_normal,
        } = self.closest_surface(ray, scratch)?;
        let inst = &self.instances[instance_index];
        let mesh = &self.meshes[inst.mesh_index];
        let [n0, n1, n2] = mesh.triangle_normals(triangle_index as usize);
        let [uv0, uv1, uv2] = mesh.triangle_uvs(triangle_index as usize);
        let w = 1.0 - u - v;

        let mut shading_normal =
            (inst.normal_matrix * (n0 * w + n1 * u + n2 * v)).normalize_or(geometric_normal);
        if shading_normal.dot(geometric_normal) < 0.0 {
            shading_normal = -shading_normal;
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "interpolated UV coordinates are returned as f32"
        )]
        let material_uv = [
            (f64::from(uv0[0]) * w + f64::from(uv1[0]) * u + f64::from(uv2[0]) * v) as f32,
            (f64::from(uv0[1]) * w + f64::from(uv1[1]) * u + f64::from(uv2[1]) * v) as f32,
        ];

        Some(SnapshotHit {
            t,
            instance_index,
            instance_id: inst.id.clone(),
            triangle_index,
            face,
            barycentric: [u, v],
            world_position,
            geometric_normal,
            shading_normal,
            material_index: inst.material_index,
            material_id: self.materials[inst.material_index].id.clone(),
            material_uv,
        })
    }

    /// Closest intersection without identifiers or material coordinates, so the path tracer
    /// allocates nothing for each ray.
    pub(crate) fn closest_surface(
        &self,
        ray: Ray,
        scratch: &mut TraceScratch,
    ) -> Option<SurfaceHit> {
        scratch.rays_traced += 1;
        if self.tlas_nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv(ray.dir);
        let mut best_t = ray.t_max;
        let mut best: Option<(usize, u32, f64, f64, HitFace)> = None;

        scratch.tlas_stack.clear();
        scratch.tlas_stack.push(0);

        while let Some(node_idx) = scratch.tlas_stack.pop() {
            let node = self.tlas_nodes[node_idx as usize];
            if node
                .bounds
                .intersect(ray.origin, inv_dir, ray.t_min, best_t)
                .is_none()
            {
                continue;
            }
            if node.count == 0 {
                let left = node.left_or_first;
                let right = node.right;
                let d_left = self.tlas_nodes[left as usize]
                    .bounds
                    .intersect(ray.origin, inv_dir, ray.t_min, best_t);
                let d_right = self.tlas_nodes[right as usize]
                    .bounds
                    .intersect(ray.origin, inv_dir, ray.t_min, best_t);
                match (d_left, d_right) {
                    (Some(dl), Some(dr)) => {
                        if dl < dr {
                            scratch.tlas_stack.push(right);
                            scratch.tlas_stack.push(left);
                        } else {
                            scratch.tlas_stack.push(left);
                            scratch.tlas_stack.push(right);
                        }
                    }
                    (Some(_), None) => scratch.tlas_stack.push(left),
                    (None, Some(_)) => scratch.tlas_stack.push(right),
                    (None, None) => {}
                }
            } else {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for &inst_u32 in &self.tlas_indices[first..end] {
                    let inst_idx = inst_u32 as usize;
                    let inst = &self.instances[inst_idx];
                    if inst
                        .bounds
                        .intersect(ray.origin, inv_dir, ray.t_min, best_t)
                        .is_none()
                    {
                        continue;
                    }
                    let local_origin = inst.local_from_world.transform_point3(ray.origin);
                    let local_dir = inst.local_from_world.transform_vector3(ray.dir);
                    if let Some((t, tri, u, v, local_front)) = self.intersect_blas_closest(
                        inst.mesh_index,
                        local_origin,
                        local_dir,
                        ray.t_min,
                        best_t,
                        &mut scratch.blas_stack,
                    ) {
                        best_t = t;
                        let is_front = local_front ^ inst.flips_winding;
                        let face = if is_front {
                            HitFace::Front
                        } else {
                            HitFace::Back
                        };
                        best = Some((inst_idx, tri, u, v, face));
                    }
                }
            }
        }

        let (instance_index, triangle_index, u, v, face) = best?;
        let inst = &self.instances[instance_index];
        let [p0, p1, p2] = self.meshes[inst.mesh_index].triangle_positions(triangle_index as usize);
        let local_pos = p0 * (1.0 - u - v) + p1 * u + p2 * v;
        let mut geometric_normal =
            (inst.normal_matrix * (p1 - p0).cross(p2 - p0)).normalize_or(DVec3::Y);
        if inst.flips_winding {
            geometric_normal = -geometric_normal;
        }
        Some(SurfaceHit {
            t: best_t,
            instance_index,
            triangle_index,
            barycentric: [u, v],
            face,
            world_position: inst.world_from_local.transform_point3(local_pos),
            geometric_normal,
        })
    }

    /// Test whether the open segment between `a` and `b` is unobstructed by any shadow-casting
    /// instance in the snapshot.
    #[must_use]
    pub fn is_segment_visible(&self, a: DVec3, b: DVec3, scratch: &mut TraceScratch) -> bool {
        scratch.rays_traced += 1;
        let delta = b - a;
        let dist = delta.length();
        if dist <= 1e-6 || self.tlas_nodes.is_empty() {
            return true;
        }
        let dir = delta / dist;
        let eps = (dist * 1e-4).clamp(1e-5, 1e-3);
        let t_min = eps;
        let t_max = (dist - eps).max(t_min);
        if t_max <= t_min {
            return true;
        }
        let inv_dir = safe_inv(dir);

        scratch.tlas_stack.clear();
        scratch.tlas_stack.push(0);

        while let Some(node_idx) = scratch.tlas_stack.pop() {
            let node = self.tlas_nodes[node_idx as usize];
            if node.bounds.intersect(a, inv_dir, t_min, t_max).is_none() {
                continue;
            }
            if node.count == 0 {
                scratch.tlas_stack.push(node.right);
                scratch.tlas_stack.push(node.left_or_first);
            } else {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for &inst_u32 in &self.tlas_indices[first..end] {
                    let inst = &self.instances[inst_u32 as usize];
                    if !inst.casts_shadow {
                        continue;
                    }
                    if inst.bounds.intersect(a, inv_dir, t_min, t_max).is_none() {
                        continue;
                    }
                    let local_origin = inst.local_from_world.transform_point3(a);
                    let local_dir = inst.local_from_world.transform_vector3(dir);
                    if self.intersect_blas_any(
                        inst.mesh_index,
                        local_origin,
                        local_dir,
                        t_min,
                        t_max,
                        &mut scratch.blas_stack,
                    ) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn intersect_blas_closest(
        &self,
        mesh_index: usize,
        origin: DVec3,
        dir: DVec3,
        t_min: f64,
        mut best_t: f64,
        stack: &mut Vec<u32>,
    ) -> Option<(f64, u32, f64, f64, bool)> {
        let mesh = &self.meshes[mesh_index];
        if mesh.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv(dir);
        let mut best = None;
        stack.clear();
        stack.push(0);

        while let Some(node_idx) = stack.pop() {
            let node = mesh.nodes[node_idx as usize];
            if node
                .bounds
                .intersect(origin, inv_dir, t_min, best_t)
                .is_none()
            {
                continue;
            }
            if node.count == 0 {
                let left = node.left_or_first;
                let right = node.right;
                let dl = mesh.nodes[left as usize]
                    .bounds
                    .intersect(origin, inv_dir, t_min, best_t);
                let dr = mesh.nodes[right as usize]
                    .bounds
                    .intersect(origin, inv_dir, t_min, best_t);
                match (dl, dr) {
                    (Some(a), Some(b)) => {
                        if a < b {
                            stack.push(right);
                            stack.push(left);
                        } else {
                            stack.push(left);
                            stack.push(right);
                        }
                    }
                    (Some(_), None) => stack.push(left),
                    (None, Some(_)) => stack.push(right),
                    (None, None) => {}
                }
            } else {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for &tri_idx in &mesh.tri_indices[first..end] {
                    let [v0, v1, v2] = mesh.triangle_positions(tri_idx as usize);
                    if let Some((t, u, v, front)) =
                        intersect_triangle(origin, dir, v0, v1, v2, t_min, best_t)
                    {
                        best_t = t;
                        best = Some((t, tri_idx, u, v, front));
                    }
                }
            }
        }
        best
    }

    fn intersect_blas_any(
        &self,
        mesh_index: usize,
        origin: DVec3,
        dir: DVec3,
        t_min: f64,
        t_max: f64,
        stack: &mut Vec<u32>,
    ) -> bool {
        let mesh = &self.meshes[mesh_index];
        if mesh.nodes.is_empty() {
            return false;
        }
        let inv_dir = safe_inv(dir);
        stack.clear();
        stack.push(0);

        while let Some(node_idx) = stack.pop() {
            let node = mesh.nodes[node_idx as usize];
            if node
                .bounds
                .intersect(origin, inv_dir, t_min, t_max)
                .is_none()
            {
                continue;
            }
            if node.count == 0 {
                stack.push(node.right);
                stack.push(node.left_or_first);
            } else {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for &tri_idx in &mesh.tri_indices[first..end] {
                    let [v0, v1, v2] = mesh.triangle_positions(tri_idx as usize);
                    if intersect_triangle(origin, dir, v0, v1, v2, t_min, t_max).is_some() {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn intersect_triangle(
    origin: DVec3,
    dir: DVec3,
    v0: DVec3,
    v1: DVec3,
    v2: DVec3,
    t_min: f64,
    t_max: f64,
) -> Option<(f64, f64, f64, bool)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t < t_min || t > t_max {
        return None;
    }
    let u_clamped = u.clamp(0.0, 1.0);
    let v_clamped = v.clamp(0.0, 1.0 - u_clamped);
    Some((t, u_clamped, v_clamped, det > 0.0))
}

fn safe_inv(v: DVec3) -> DVec3 {
    DVec3::new(
        if v.x.abs() > 1e-30 {
            1.0 / v.x
        } else {
            f64::INFINITY.copysign(v.x)
        },
        if v.y.abs() > 1e-30 {
            1.0 / v.y
        } else {
            f64::INFINITY.copysign(v.y)
        },
        if v.z.abs() > 1e-30 {
            1.0 / v.z
        } else {
            f64::INFINITY.copysign(v.z)
        },
    )
}

fn transform_aabb(local: Aabb, m: DMat4) -> Aabb {
    let mut out = Aabb::empty();
    for ix in 0..2 {
        for iy in 0..2 {
            for iz in 0..2 {
                let p = DVec3::new(
                    if ix == 0 { local.min.x } else { local.max.x },
                    if iy == 0 { local.min.y } else { local.max.y },
                    if iz == 0 { local.min.z } else { local.max.z },
                );
                out.expand_point(m.transform_point3(p));
            }
        }
    }
    out
}

fn decode_octahedral(oct: [i16; 2]) -> DVec3 {
    let x = (f64::from(oct[0]) / 32767.0).clamp(-1.0, 1.0);
    let y = (f64::from(oct[1]) / 32767.0).clamp(-1.0, 1.0);
    let z = 1.0 - x.abs() - y.abs();
    let (nx, ny) = if z < 0.0 {
        let sx = if x >= 0.0 { 1.0 } else { -1.0 };
        let sy = if y >= 0.0 { 1.0 } else { -1.0 };
        ((1.0 - y.abs()) * sx, (1.0 - x.abs()) * sy)
    } else {
        (x, y)
    };
    DVec3::new(nx, ny, z).normalize_or(DVec3::Z)
}
