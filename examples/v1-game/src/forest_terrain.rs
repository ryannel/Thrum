//! One pinned forest valley binding shared by the cooked draw, fixed collision,
//! ground classes, planting mask, drainage inputs, running river and mist grid.

use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex},
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use thrum_asset::{ContentHash, Head};
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
use thrum_asset_gpu::MaterialReload;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, MaterialHook, MeshLod, MeshPlacement,
    ground::GroundLayout,
};
use thrum_cloud_model::{Surface as MistSurface, SurfacePoint};
use thrum_core::profile::Number;
use thrum_rain_model::Ground as DrainageGround;
use thrum_sim3d::{FixedLevel, Heightfield, PieceBuilder};
use thrum_water::Water;
use thrum_water_model::{
    Bed, Body, BodyKind, FlowBands, FlowBandsProfile, Gauge, Map, RiverFile, Stage,
};

use crate::SceneCamera;

const DETAIL_SOURCE: &str = include_str!("../assets/forest-terrain/surface.wgsl");
const DETAIL_NAME: &str = "forest surface detail";

/// Authored ground surface class exported through the valley's C05 binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundClass {
    /// Forest soil suitable for planting.
    Earth,
    /// Conifer needle litter over forest soil.
    Needles,
    /// Loose alpine scree / talus.
    Scree,
    /// Exposed bedrock or stony river margin.
    Rock,
}

impl GroundClass {
    /// Canonical lowercase label for serialized receipts.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Earth => "earth",
            Self::Needles => "needles",
            Self::Scree => "scree",
            Self::Rock => "rock",
        }
    }

    fn from_code(code: u8) -> Result<Self, ForestValleyError> {
        match code {
            0 => Ok(Self::Earth),
            1 => Ok(Self::Needles),
            2 => Ok(Self::Scree),
            3 => Ok(Self::Rock),
            _ => Err(fault(format!("unknown ground class code {code}"))),
        }
    }
}

/// Ground contact, planting mask and drainage inputs at one world position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundSample {
    /// Fine triangle height in metres.
    pub height_m: f32,
    /// Fine triangle slope magnitude (`hypot(dh/dx, dh/dz)`).
    pub slope: f32,
    /// Unit upward normal of the fine triangle.
    pub normal: [f32; 3],
    /// Authored ground class at this position.
    pub class: GroundClass,
    /// World-space planting weight in `[0.0, 1.0]`.
    pub planting_weight: f32,
    /// Surface micro-relief depth in metres for PUDDLES drainage.
    pub relief_m: f32,
}

/// Fine bed heights, slopes, relief and ground classes sampled from the valley binding for PUDDLES.
#[derive(Clone, Debug)]
pub struct DrainagePatch {
    /// PUDDLES drainage ground height lattice (`thrum_rain_model::Ground`).
    pub ground: DrainageGround,
    /// Per-cell slope magnitudes from the same fine triangles.
    pub slopes: Vec<f32>,
    /// Per-cell surface micro-relief depths in metres.
    pub relief_m: Vec<f32>,
    /// Per-cell ground classes.
    pub classes: Vec<GroundClass>,
}

struct HeightGrid {
    nx: usize,
    nz: usize,
    step: f32,
    x0: f32,
    z0: f32,
    heights: Vec<f32>,
}

impl HeightGrid {
    fn decode(bytes: &[u8]) -> Result<Self, ForestValleyError> {
        if bytes.len() < 28 {
            return Err(fault("fine ground packet truncated"));
        }
        let version = u32::from_le_bytes(bytes[0..4].try_into().map_err(fault)?);
        let nx = i32::from_le_bytes(bytes[4..8].try_into().map_err(fault)?);
        let nz = i32::from_le_bytes(bytes[8..12].try_into().map_err(fault)?);
        let step = f32::from_le_bytes(bytes[12..16].try_into().map_err(fault)?);
        let x0 = f32::from_le_bytes(bytes[16..20].try_into().map_err(fault)?);
        let z0 = f32::from_le_bytes(bytes[24..28].try_into().map_err(fault)?);
        if version != 1 || nx < 2 || nz < 2 || !step.is_finite() || step <= 0.0 {
            return Err(fault("invalid fine ground header"));
        }
        let (nx, nz) = (
            usize::try_from(nx).map_err(fault)?,
            usize::try_from(nz).map_err(fault)?,
        );
        let count = nx
            .checked_mul(nz)
            .ok_or_else(|| fault("ground grid overflow"))?;
        if bytes.len() != 28 + count * 4 {
            return Err(fault("fine ground payload size mismatch"));
        }
        let (chunks, _) = bytes[28..].as_chunks::<4>();
        let heights = chunks.iter().copied().map(f32::from_le_bytes).collect();
        Ok(Self {
            nx,
            nz,
            step,
            x0,
            z0,
            heights,
        })
    }

    /// Evaluate the exact 00-11 diagonal fine triangle at `(x, z)`, or `None` outside the valley.
    fn triangle_sample(&self, x: f32, z: f32) -> Option<TriangleHit> {
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let gx = (x - self.x0) / self.step;
        let gz = (z - self.z0) / self.step;
        let max_x = (self.nx - 1) as f32;
        let max_z = (self.nz - 1) as f32;
        if gx < 0.0 || gz < 0.0 || gx > max_x || gz > max_z {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped within bounded grid dimensions"
        )]
        let ix = (gx.floor() as usize).min(self.nx - 2);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped within bounded grid dimensions"
        )]
        let iz = (gz.floor() as usize).min(self.nz - 2);
        let u = gx - ix as f32;
        let v = gz - iz as f32;
        let a = iz * self.nx + ix;
        let h00 = self.heights[a];
        let h10 = self.heights[a + 1];
        let h01 = self.heights[a + self.nx];
        let h11 = self.heights[a + self.nx + 1];
        let (height_m, dhdx, dhdz) = if v >= u {
            // Upper triangle: (0,0), (0,1), (1,1)
            let h = (1.0 - v) * h00 + (v - u) * h01 + u * h11;
            (h, (h11 - h01) / self.step, (h01 - h00) / self.step)
        } else {
            // Lower triangle: (0,0), (1,1), (1,0)
            let h = (1.0 - u) * h00 + (u - v) * h10 + v * h11;
            (h, (h10 - h00) / self.step, (h11 - h10) / self.step)
        };
        let slope = dhdx.hypot(dhdz);
        let normal = glam::Vec3::new(-dhdx, 1.0, -dhdz).normalize().to_array();
        Some(TriangleHit {
            height_m,
            slope,
            normal,
            ix,
            iz,
            u,
            v,
        })
    }
}

struct TriangleHit {
    height_m: f32,
    slope: f32,
    normal: [f32; 3],
    ix: usize,
    iz: usize,
    u: f32,
    v: f32,
}

struct SurfaceFields {
    nx: usize,
    nz: usize,
    words: Vec<u32>,
}

impl SurfaceFields {
    fn decode(
        bytes: &[u8],
        expected_nx: usize,
        expected_nz: usize,
    ) -> Result<Self, ForestValleyError> {
        if bytes.len() < 28 {
            return Err(fault("surface fields packet truncated"));
        }
        let version = u32::from_le_bytes(bytes[0..4].try_into().map_err(fault)?);
        let nx = usize::try_from(i32::from_le_bytes(bytes[4..8].try_into().map_err(fault)?))
            .map_err(fault)?;
        let nz = usize::try_from(i32::from_le_bytes(bytes[8..12].try_into().map_err(fault)?))
            .map_err(fault)?;
        if version != 1 || nx != expected_nx || nz != expected_nz {
            return Err(fault("surface fields header disagrees with fine ground"));
        }
        let count = nx
            .checked_mul(nz)
            .ok_or_else(|| fault("surface grid overflow"))?;
        if bytes.len() != 28 + count * 4 {
            return Err(fault("surface fields payload size mismatch"));
        }
        let (chunks, _) = bytes[28..].as_chunks::<4>();
        let words = chunks.iter().copied().map(u32::from_le_bytes).collect();
        Ok(Self { nx, nz, words })
    }

    fn sample(
        &self,
        ix: usize,
        iz: usize,
        u: f32,
        v: f32,
    ) -> Result<(GroundClass, f32, f32), ForestValleyError> {
        let nearest_x = if u >= 0.5 { ix + 1 } else { ix }.min(self.nx - 1);
        let nearest_z = if v >= 0.5 { iz + 1 } else { iz }.min(self.nz - 1);
        let word = self.words[nearest_z * self.nx + nearest_x];
        let class = GroundClass::from_code((word & 0xFF) as u8)?;
        let idx = |x, z| self.words[z * self.nx + x];
        let weight_at = |w: u32| f32::from(((w >> 8) & 0xFF) as u8) / 255.0;
        let relief_at = |w: u32| f32::from(((w >> 16) & 0xFFFF) as u16) * 0.0001;
        let w00 = idx(ix, iz);
        let w10 = idx(ix + 1, iz);
        let w01 = idx(ix, iz + 1);
        let w11 = idx(ix + 1, iz + 1);
        let (a, b, c) = if v >= u {
            (1.0 - v, v - u, u)
        } else {
            (1.0 - u, u - v, v)
        };
        let mid = if v >= u { w01 } else { w10 };
        let planting =
            (a * weight_at(w00) + b * weight_at(mid) + c * weight_at(w11)).clamp(0.0, 1.0);
        let relief = a * relief_at(w00) + b * relief_at(mid) + c * relief_at(w11);
        Ok((class, planting, relief))
    }
}

/// One granite boulder of the valley's bank kit, as the binding places it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankBoulder {
    /// World translation in metres, local y = 0 seated on the ground.
    pub translation: [f32; 3],
    /// Turn about +y in degrees, as the cooked draw applies it.
    pub yaw_degrees: f32,
    /// Scale on each local axis.
    pub scale: [f32; 3],
}

/// The solved river's still depth and level on its bed lattice.
#[derive(Clone, Debug, PartialEq)]
pub struct RiverDepths {
    /// World x and z of node (0, 0).
    pub origin: [f64; 2],
    /// Metres between nodes.
    pub spacing: f64,
    /// Nodes along x and z.
    pub size: [usize; 2],
    /// Still depth in metres at each node, x fastest; zero where dry.
    pub depth: Vec<f32>,
    /// Water level in metres at each wet node; NaN where dry.
    pub level: Vec<f32>,
}

/// The pinned patch set, fine collision, surface fields, river and saved views of the bounded valley.
pub struct ForestValley {
    binding: Binding,
    level: FixedLevel,
    grid: HeightGrid,
    surface: Option<SurfaceFields>,
    river_bytes: Option<Vec<u8>>,
    head: Head,
}

#[derive(Deserialize)]
struct Binding {
    schema: u32,
    ground_sha256: String,
    #[serde(default)]
    surface_sha256: Option<String>,
    material_detail_sha256: Option<String>,
    #[serde(default)]
    detail_normal: Option<DetailNormal>,
    #[serde(default)]
    bank_kit: Option<BankKit>,
    #[serde(default)]
    river: Option<RiverMeta>,
    #[serde(default)]
    landmarks: BTreeMap<String, [f32; 2]>,
    cooked_root: String,
    cooked_epoch: u32,
    cooked_generation: u64,
    tiles: Vec<Tile>,
    routes: BTreeMap<String, Vec<View>>,
}

/// The pinned rock shading normal, with its authored projection scale and strength.
#[derive(Deserialize)]
struct DetailNormal {
    texture: String,
    metres_per_repeat: f32,
    strength: f32,
}

#[derive(Deserialize)]
struct BankKit {
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    delivery_root: String,
    placements: Vec<BankPlacement>,
}

#[derive(Deserialize)]
struct BankPlacement {
    role: String,
    mesh: String,
    texture: String,
    detail_normal: Option<String>,
    #[serde(default = "default_one")]
    detail_metres_per_repeat: f32,
    #[serde(default = "default_one")]
    detail_strength: f32,
    translation_m: [f32; 3],
    #[serde(default)]
    yaw_degrees: f32,
    #[serde(default = "default_scale")]
    scale: [f32; 3],
    #[serde(default = "default_colour")]
    base_colour: [f32; 4],
    roughness: f32,
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    #[serde(default)]
    triangles: u32,
}

fn default_one() -> f32 {
    1.0
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_colour() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Deserialize)]
struct RiverMeta {
    sha256: String,
    key: String,
    bed_origin: [f64; 2],
    bed_spacing: f64,
    bed_size: [usize; 2],
    receiver_name: String,
    receiver_level: f64,
    default_gauge: f64,
}

#[derive(Deserialize)]
struct Tile {
    /// Column and row of the tile in the valley grid.
    #[serde(default)]
    patch: Option<[i64; 2]>,
    texture: String,
    min: [f32; 3],
    max: [f32; 3],
    lods: Vec<Lod>,
}

#[derive(Deserialize)]
struct Lod {
    mesh: String,
    error_m: f32,
}

#[derive(Deserialize)]
struct View {
    position_m: [f32; 3],
    target_m: [f32; 3],
}

/// Why a forest valley cannot be opened.
#[derive(Debug)]
pub struct ForestValleyError(String);

impl fmt::Display for ForestValleyError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for ForestValleyError {}

impl ForestValley {
    /// Open the source binding and its SIM-3D heightfield.
    ///
    /// # Errors
    /// Refuses a malformed manifest, wrong fine ground or unsupported heightfield.
    pub fn open(manifest: &str, ground: &[u8]) -> Result<Self, ForestValleyError> {
        Self::open_internal(manifest, ground, None, None, false)
    }

    /// Open the source binding together with `surface.bin` and solved `river.bin`.
    ///
    /// Refuses activation when `valley.json` pins `surface_sha256` or `river` and the
    /// corresponding file bytes are missing.
    ///
    /// # Errors
    /// Refuses a malformed manifest, missing pinned file, hash mismatch or unsupported packet.
    pub fn open_with_extras(
        manifest: &str,
        ground: &[u8],
        surface_bytes: Option<&[u8]>,
        river_bytes: Option<&[u8]>,
    ) -> Result<Self, ForestValleyError> {
        Self::open_internal(manifest, ground, surface_bytes, river_bytes, true)
    }

    fn open_internal(
        manifest: &str,
        ground: &[u8],
        surface_bytes: Option<&[u8]>,
        river_bytes: Option<&[u8]>,
        require_extras: bool,
    ) -> Result<Self, ForestValleyError> {
        let binding: Binding = serde_json::from_str(manifest).map_err(fault)?;
        if binding.schema != 1
            || binding.ground_sha256 != format!("{:x}", Sha256::digest(ground))
            || binding
                .material_detail_sha256
                .as_ref()
                .is_some_and(|expected| *expected != format!("{:x}", Sha256::digest(DETAIL_SOURCE)))
            || binding.tiles.is_empty()
        {
            return Err(fault(
                "forest valley schema, ground/material hash or tile set disagrees",
            ));
        }
        let head = Head {
            manifest: ContentHash::from_hex(&binding.cooked_root)
                .ok_or_else(|| fault("forest valley cooked root is not a content hash"))?,
            generation: binding.cooked_generation,
            epoch: binding.cooked_epoch,
        };
        let grid = HeightGrid::decode(ground)?;
        let surface = match (surface_bytes, &binding.surface_sha256) {
            (Some(bytes), Some(expected)) => {
                if *expected != format!("{:x}", Sha256::digest(bytes)) {
                    return Err(fault("forest valley surface.bin hash disagrees"));
                }
                Some(SurfaceFields::decode(bytes, grid.nx, grid.nz)?)
            }
            (Some(bytes), None) => Some(SurfaceFields::decode(bytes, grid.nx, grid.nz)?),
            (None, Some(_)) if require_extras => {
                return Err(fault(
                    "forest valley pins surface.bin but none was supplied",
                ));
            }
            (None, _) => None,
        };
        let river_bytes = match (river_bytes, &binding.river) {
            (Some(bytes), Some(meta)) => {
                if meta.sha256 != format!("{:x}", Sha256::digest(bytes)) {
                    return Err(fault("forest valley river.bin hash disagrees"));
                }
                Some(bytes.to_vec())
            }
            (None, Some(_)) if require_extras => {
                return Err(fault("forest valley pins river.bin but none was supplied"));
            }
            _ => None,
        };
        let field = Heightfield::decode(ground).map_err(fault)?;
        let piece = PieceBuilder::default()
            .heightfield(0, field)
            .map_err(fault)?;
        let level = FixedLevel::assemble(&[piece]);
        Ok(Self {
            binding,
            level,
            grid,
            surface,
            river_bytes,
            head,
        })
    }

    /// Texture samples per fragment of each terrain shading path the binding selects.
    ///
    /// The forward material reads base colour, ORM and emissive. A bound detail normal adds
    /// at most one gradient sample for each of its three world projection charts. The Sun
    /// depth pass reads no material.
    #[must_use]
    pub fn material_samples(&self) -> serde_json::Value {
        if self.binding.detail_normal.is_some() {
            serde_json::json!({"forward_detail": 3 + 3, "sun_depth": 0})
        } else {
            serde_json::json!({"forward": 3, "sun_depth": 0})
        }
    }

    /// The configured placement index of one tile level, in binding order.
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    fn placement_index(&self, surface: usize, level: usize) -> Option<usize> {
        let tile = self.binding.tiles.get(surface)?;
        (level < tile.lods.len()).then(|| {
            self.binding.tiles[..surface]
                .iter()
                .map(|tile| tile.lods.len())
                .sum::<usize>()
                + level
        })
    }

    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    fn tile_placement_count(&self) -> usize {
        self.binding.tiles.iter().map(|tile| tile.lods.len()).sum()
    }

    /// The immutable cooked publication this valley is bound to.
    #[must_use]
    pub fn publication(&self) -> Head {
        self.head
    }

    /// The collision level, containing the pinned fine triangles regardless of the visible level.
    #[must_use]
    pub fn collision(&self) -> &FixedLevel {
        &self.level
    }

    /// The valley's heightfield piece, the one piece of its collision.
    #[must_use]
    pub fn ground_piece(&self) -> &thrum_sim3d::Piece {
        &self.level.pieces()[0]
    }

    /// Placements of the bank kit's granite boulders, in binding order. Empty
    /// for a bare binding.
    #[must_use]
    pub fn bank_boulders(&self) -> Vec<BankBoulder> {
        self.binding.bank_kit.as_ref().map_or_else(Vec::new, |kit| {
            kit.placements
                .iter()
                .filter(|prop| prop.role == "granite")
                .map(|prop| BankBoulder {
                    translation: prop.translation_m,
                    yaw_degrees: prop.yaw_degrees,
                    scale: prop.scale,
                })
                .collect()
        })
    }

    /// The solved river's still depth and water level at every node of its
    /// bed lattice, if a river is bound.
    ///
    /// # Errors
    /// Refuses what [`Self::prepare_river_map`] refuses.
    pub fn river_depths(&self) -> Result<Option<RiverDepths>, ForestValleyError> {
        let (Some(meta), Some(map)) = (&self.binding.river, self.prepare_river_map()?) else {
            return Ok(None);
        };
        let [nx, nz] = meta.bed_size;
        let mut depth = Vec::with_capacity(nx * nz);
        let mut level = Vec::with_capacity(nx * nz);
        for iz in 0..nz {
            for ix in 0..nx {
                let x = meta.bed_origin[0] + ix as f64 * meta.bed_spacing;
                let z = meta.bed_origin[1] + iz as f64 * meta.bed_spacing;
                let sample = map
                    .sample([x, z])
                    .filter(|s| s.depth.is_finite() && s.depth > 0.0);
                #[expect(clippy::cast_possible_truncation, reason = "metres within the valley")]
                {
                    depth.push(sample.as_ref().map_or(0.0, |s| s.depth as f32));
                    level.push(sample.as_ref().map_or(f32::NAN, |s| s.row.level as f32));
                }
            }
        }
        Ok(Some(RiverDepths {
            origin: meta.bed_origin,
            spacing: meta.bed_spacing,
            size: meta.bed_size,
            depth,
            level,
        }))
    }

    /// Named world-space landmark `[x, z]` from the C05 binding, if present.
    #[must_use]
    pub fn landmark(&self, name: &str) -> Option<[f32; 2]> {
        self.binding.landmarks.get(name).copied()
    }

    /// Fine ground height in metres, absent beyond the valley boundary.
    ///
    /// # Errors
    /// Refuses nonfinite coordinates and coordinates outside the SIM-3D query domain.
    pub fn ground_height(&self, x: f32, z: f32) -> Result<Option<f32>, ForestValleyError> {
        self.level
            .ground_height(Number::literal(x), Number::literal(z), 1)
            .map(|hit| hit.map(|height| f32::from_bits(height.to_bits())))
            .map_err(fault)
    }

    /// Query fine height, slope, normal, ground class, planting weight and drainage relief
    /// at `(x, z)`. Returns `Ok(None)` beyond the valley boundary.
    ///
    /// # Errors
    /// Refuses nonfinite coordinates or missing/invalid surface fields.
    pub fn ground_sample(&self, x: f32, z: f32) -> Result<Option<GroundSample>, ForestValleyError> {
        if !x.is_finite() || !z.is_finite() {
            return Err(fault("ground_sample requires finite coordinates"));
        }
        let Some(hit) = self.grid.triangle_sample(x, z) else {
            return Ok(None);
        };
        let (class, planting_weight, relief_m) = match &self.surface {
            Some(fields) => fields.sample(hit.ix, hit.iz, hit.u, hit.v)?,
            None => (GroundClass::Rock, 0.0, 0.002),
        };
        Ok(Some(GroundSample {
            height_m: hit.height_m,
            slope: hit.slope,
            normal: hit.normal,
            class,
            planting_weight,
            relief_m,
        }))
    }

    /// Sample fine bed heights, slopes, relief and ground classes for PUDDLES drainage
    /// over a world-space lattice.
    ///
    /// # Errors
    /// Refuses invalid dimensions, points outside the valley or invalid drainage ground.
    pub fn drainage_patch(
        &self,
        origin: [f64; 2],
        spacing: f64,
        size: [usize; 2],
    ) -> Result<DrainagePatch, ForestValleyError> {
        let count = size[0]
            .checked_mul(size[1])
            .ok_or_else(|| fault("drainage patch size overflow"))?;
        let mut heights = Vec::with_capacity(count);
        let mut slopes = Vec::with_capacity(count);
        let mut relief_m = Vec::with_capacity(count);
        let mut classes = Vec::with_capacity(count);
        for iz in 0..size[1] {
            let z = origin[1] + (iz as f64 + 0.5) * spacing;
            for ix in 0..size[0] {
                let x = origin[0] + (ix as f64 + 0.5) * spacing;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "world metres within the bounded valley"
                )]
                let sample = self
                    .ground_sample(x as f32, z as f32)?
                    .ok_or_else(|| fault(format!("drainage cell ({x}, {z}) outside valley")))?;
                heights.push(f64::from(sample.height_m));
                slopes.push(sample.slope);
                relief_m.push(sample.relief_m);
                classes.push(sample.class);
            }
        }
        let ground = DrainageGround::new(origin, spacing, size, heights).map_err(fault)?;
        Ok(DrainagePatch {
            ground,
            slopes,
            relief_m,
            classes,
        })
    }

    /// Sample the fine triangles at the world-space centres of a WATERS bed lattice.
    ///
    /// # Errors
    /// Refuses points outside the valley or an invalid bed lattice.
    pub fn prepare_bed(
        &self,
        origin: [f64; 2],
        spacing: f64,
        size: [usize; 2],
    ) -> Result<Bed, ForestValleyError> {
        let count = size[0]
            .checked_mul(size[1])
            .ok_or_else(|| fault("bed lattice overflow"))?;
        let mut heights = Vec::with_capacity(count);
        for iz in 0..size[1] {
            let z = origin[1] + iz as f64 * spacing;
            for ix in 0..size[0] {
                let x = origin[0] + ix as f64 * spacing;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "aligned bed coordinates fit f32 within the valley"
                )]
                let h = self
                    .ground_height(x as f32, z as f32)?
                    .ok_or_else(|| fault(format!("bed centre ({x}, {z}) outside valley")))?;
                heights.push(f64::from(h));
            }
        }
        Bed::new(origin, spacing, size, heights).map_err(|e| fault(format!("{e:?}")))
    }

    /// Prepare the WATERS map from the pinned fine bed and solved `river.bin`, if bound.
    ///
    /// # Errors
    /// Refuses a mismatched river key, invalid bed or water model error.
    pub fn prepare_river_map(&self) -> Result<Option<Map>, ForestValleyError> {
        let (Some(meta), Some(bytes)) = (&self.binding.river, &self.river_bytes) else {
            return Ok(None);
        };
        let key = decode_hex32(&meta.key)?;
        let file = RiverFile::read(bytes, &key).map_err(|e| fault(format!("{e:?}")))?;
        let bed = self.prepare_bed(meta.bed_origin, meta.bed_spacing, meta.bed_size)?;
        // Short-cascade calm-wind ripple gains on the sheltered mountain stream:
        // long swells stay zero while cascades 2-3 gently ripple the pool mirror.
        let river_wind_gains: [f64; 4] = [0.0, 0.0, 0.25, 0.65];
        let receiver = Body {
            name: meta.receiver_name.clone(),
            kind: BodyKind::Basin {
                seed: [-33.5, 42.0],
            },
            level: meta.receiver_level,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 40.0,
            gains: river_wind_gains,
        };
        let mut bodies = vec![receiver];
        let mut reach_ids = Vec::new();
        for reach in &file.reaches {
            let chart = reach
                .chart(&bed, |name| (name == meta.receiver_name).then_some(0))
                .map_err(|e| fault(format!("{e:?}")))?;
            reach_ids.push(bodies.len());
            bodies.push(Body {
                name: reach.name.clone(),
                kind: BodyKind::Chart(chart),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 40.0,
                gains: river_wind_gains,
            });
        }
        let mut map = Map::prepare(
            bed.clone(),
            bodies,
            thrum_water_model::Profile {
                margin_height: 0.25,
                swash_ratio: 0.0,
            },
        )
        .map_err(|e| fault(format!("{e:?}")))?;
        let [low, high] = file.gauge_range();
        let river = file
            .river(
                &bed,
                "Forest bend",
                &reach_ids,
                Gauge::Stage(Stage {
                    min: low,
                    max: high,
                    value: meta.default_gauge.clamp(low, high),
                }),
            )
            .map_err(|e| fault(format!("{e:?}")))?;
        map.add_river(river).map_err(|e| fault(format!("{e:?}")))?;
        map.set_flow_bands(Some(
            FlowBands::new(FlowBandsProfile::default()).map_err(|e| fault(format!("{e:?}")))?,
        ));
        map.set_forcing(&calm_forcing())
            .map_err(|e| fault(format!("{e:?}")))?;
        Ok(Some(map))
    }

    /// Build the GPU water contribution for the calm-wind running river.
    ///
    /// # Errors
    /// Refuses invalid spectrum or water profile setup.
    pub fn prepare_river_water(map: Arc<Mutex<Map>>) -> Result<Water, ForestValleyError> {
        let forcing = calm_forcing();
        let spectrum = thrum_sea_model::Spectrum::build(&forcing).map_err(fault)?;
        let profile = thrum_water::Profile {
            deep_scatter: [0.005, 0.032, 0.055],
            optics: Some(thrum_water::Optics {
                extinction: [0.68, 0.30, 0.22],
                mirror_limit: 0.045,
                ..thrum_water::Optics::default()
            }),
            scene_mirror: true,
            caustics: true,
            // Bank-walk camera stays dry above the shallow stream; omitting underwater
            // lens history keeps fragment sampled textures <= 16 on WebGPU Portable.
            underwater: false,
            ..thrum_water::Profile::default()
        };
        let mut water = Water::mapped(map, spectrum, profile).map_err(fault)?;
        let _foam = water.enable_foam([0.0, 0.0]).map_err(fault)?;
        Ok(water)
    }

    /// Prepare the CLOUDS mist surface grid for the bound terrain and river state.
    ///
    /// Supplies fine ground height at every node, and adds the solved river level only where
    /// WATERS reports positive depth. Dry nodes, including zero-depth waterline nodes, receive
    /// `water: None`. Refresh this grid whenever the bound river state changes.
    ///
    /// # Errors
    /// Refuses invalid grid parameters or nodes outside the valley.
    pub fn prepare_mist_surface(
        &self,
        map: &Map,
        origin: [f64; 2],
        size: [usize; 2],
        spacing: f64,
        window: f64,
    ) -> Result<MistSurface, ForestValleyError> {
        let count = size[0]
            .checked_mul(size[1])
            .ok_or_else(|| fault("mist surface overflow"))?;
        let mut nodes = Vec::with_capacity(count);
        for iz in 0..size[1] {
            let z = origin[1] + iz as f64 * spacing;
            for ix in 0..size[0] {
                let x = origin[0] + ix as f64 * spacing;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "world metres within the bounded valley"
                )]
                let ground = f64::from(
                    self.ground_height(x as f32, z as f32)?
                        .ok_or_else(|| fault(format!("mist node ({x}, {z}) outside valley")))?,
                );
                let water = map
                    .sample([x, z])
                    .filter(|s| s.depth > 0.0)
                    .map(|s| s.row.level);
                nodes.push(SurfacePoint { ground, water });
            }
        }
        MistSurface::new(origin, size, spacing, window, &nodes).map_err(fault)
    }

    /// The opening camera of one of the recorded approaches.
    ///
    /// # Errors
    /// Refuses an unknown approach or an invalid authored camera.
    pub fn camera(&self, route: &str) -> Result<SceneCamera, ForestValleyError> {
        let first = self
            .binding
            .routes
            .get(route)
            .and_then(|route| route.first())
            .ok_or_else(|| fault(format!("unknown forest approach {route}")))?;
        SceneCamera::perspective(
            first.position_m,
            first.target_m,
            50_f32.to_radians(),
            0.1,
            2600.0,
        )
        .map_err(fault)
    }

    /// The tiles sharing each side of `tile`, in `thrum_asset_gpu::ground::side` order.
    fn tile_neighbours(&self, tile: &Tile) -> [Option<usize>; 4] {
        let Some([col, row]) = tile.patch else {
            return [None; 4];
        };
        let at = |dc: i64, dr: i64| {
            self.binding
                .tiles
                .iter()
                .position(|other| other.patch == Some([col + dc, row + dr]))
        };
        [at(-1, 0), at(1, 0), at(0, -1), at(0, 1)]
    }

    /// Prepare all tile levels and bank-kit placements for the one pinned publication.
    ///
    /// # Errors
    /// Refuses an unmatched remote publication or invalid tile layout.
    pub fn prepare(&self, source: CookedSource) -> Result<CookedAssets, ForestValleyError> {
        if let CookedSource::Remote(feed) = &source
            && feed
                .generation()
                .is_none_or(|generation| generation.head() != self.head)
        {
            return Err(fault(
                "forest valley was not bound to the fetched publication",
            ));
        }
        let mut config = CookedConfig::new(source, Vec::new());
        config.pinned = Some(self.head);
        config.upload_budget = thrum_asset_gpu::COPY_UNIT;
        config.draw_path = CookedDrawPath::Direct;
        for tile in &self.binding.tiles {
            let mut levels = Vec::new();
            for level in &tile.lods {
                let mut placement = MeshPlacement::new(&level.mesh, &tile.texture);
                placement.material.roughness = 0.91;
                if let Some(detail) = &self.binding.detail_normal {
                    // Every level shares one world-space chart, so a level change keeps the relief.
                    // Soften cliff-scale rock relief on the four gentle valley-floor tiles touching
                    // the dressed bank so no harsh normal-map step appears under low grazing sun.
                    let near_bank_tile = self.binding.bank_kit.is_some()
                        && tile.min[0] < 20.0
                        && tile.max[0] > -24.0
                        && tile.min[2] < 36.0
                        && tile.max[2] > -50.0;
                    let strength = if near_bank_tile {
                        0.85
                    } else {
                        detail.strength
                    };
                    placement = placement
                        .detail_normal(&detail.texture)
                        .detail_relief(detail.metres_per_repeat, strength);
                }
                levels.push((config.meshes.len(), level.error_m));
                config.meshes.push(placement);
            }
            config.mesh_lods.push(MeshLod {
                levels,
                min: tile.min,
                max: tile.max,
                pixel_error: 3.5,
            });
            config.ground_layout.push(GroundLayout {
                page: u32::try_from(config.ground_layout.len()).map_err(fault)?,
                neighbours: self.tile_neighbours(tile),
                // Every level keeps the full fine edge chain, so no level needs a stitch.
                stitches: Vec::new(),
            });
        }
        if let Some(kit) = &self.binding.bank_kit {
            for prop in &kit.placements {
                let mut placement = MeshPlacement::new(&prop.mesh, &prop.texture);
                placement.material.base_colour = prop.base_colour;
                placement.material.roughness = prop.roughness;
                placement.material.metalness = 0.0;
                if let Some(normal) = &prop.detail_normal {
                    placement = placement
                        .detail_normal(normal)
                        .detail_relief(prop.detail_metres_per_repeat, prop.detail_strength);
                }
                let mat = glam::Mat4::from_scale_rotation_translation(
                    glam::Vec3::from_array(prop.scale),
                    glam::Quat::from_rotation_y(-prop.yaw_degrees.to_radians()),
                    glam::Vec3::from_array(prop.translation_m),
                );
                placement.transform = mat.to_cols_array_2d();
                config.meshes.push(placement);
            }
        }
        let assets = CookedAssets::new(config).map_err(fault)?;
        if self.binding.material_detail_sha256.is_some() {
            // Queue the authored material before attachment. In Chrome its
            // cold pipeline compile belongs to preload, never the active walk.
            assets.material().request(MaterialHook {
                name: DETAIL_NAME.to_owned(),
                source: DETAIL_SOURCE.to_owned(),
            });
        }
        Ok(assets)
    }
}

fn calm_forcing() -> thrum_sea_model::Forcing {
    // Gentle Beaufort 1 valley air: calm enough for a reflective pool while giving
    // delicate micro-ripples that break up planar mirror aliasing on distant ridges.
    thrum_sea_model::Forcing {
        wind_speed: 1.4,
        wind_direction: 0.6,
        fetch: 80.0,
        swells: Vec::new(),
    }
}

fn decode_hex32(hex: &str) -> Result<[u8; 32], ForestValleyError> {
    if hex.len() != 64 {
        return Err(fault("expected 64-character hex key"));
    }
    let mut out = [0_u8; 32];
    let (chunks, _) = hex.as_bytes().as_chunks::<2>();
    for (slot, chunk) in out.iter_mut().zip(chunks) {
        let s = std::str::from_utf8(chunk).map_err(fault)?;
        *slot = u8::from_str_radix(s, 16).map_err(fault)?;
    }
    Ok(out)
}

fn fault(error: impl fmt::Display) -> ForestValleyError {
    ForestValleyError(error.to_string())
}

pub(crate) struct LoadedForest {
    pub(crate) valley: Arc<ForestValley>,
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) detail: Option<MaterialReload>,
    pub(crate) stats: Arc<Mutex<thrum_asset_gpu::CookedStats>>,
    pub(crate) fauna_stats: Option<Arc<Mutex<thrum_asset_gpu::CookedStats>>>,
    /// Whether a route's eye walks the ground at standing height. The
    /// navigation selection's views keep their authored eyes, above the valley.
    pub(crate) walked: bool,
}

impl LoadedForest {
    pub(crate) fn new(valley: Arc<ForestValley>, assets: &CookedAssets) -> Self {
        Self {
            #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
            detail: valley
                .binding
                .material_detail_sha256
                .as_ref()
                .map(|_| assets.material()),
            valley,
            stats: assets.stats(),
            fauna_stats: None,
            walked: true,
        }
    }

    pub(crate) fn walk_eye(&self, mut eye: [f32; 3]) -> Result<[f32; 3], String> {
        // Only a fully drawn publication admits a routed walk on its collision.
        let stats = self.stats.lock().map_err(|error| error.to_string())?;
        if stats.drawn_manifest_hash != Some(self.valley.publication().manifest) {
            return Err("forest walk needs the pinned terrain resident".into());
        }
        drop(stats);
        if !self.walked {
            return Ok(eye);
        }
        eye[1] = self
            .valley
            .ground_height(eye[0], eye[2])
            .map_err(|error| error.to_string())?
            .ok_or("forest walk left the fine ground")?
            + 1.65;
        Ok(eye)
    }
}

#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
impl LoadedForest {
    pub(crate) fn detail_ready(detail: &MaterialReload) -> Result<bool, String> {
        if let Some(outcome) = detail.take_outcomes().into_iter().find(|outcome| {
            matches!(
                outcome,
                thrum_asset_gpu::MaterialOutcome::Rejected { .. }
                    | thrum_asset_gpu::MaterialOutcome::Dropped { .. }
            )
        }) {
            return Err(outcome.to_string());
        }
        Ok(detail.accepted().as_deref() == Some(DETAIL_NAME) && !detail.restoring())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn contact_samples(&self) -> Result<serde_json::Value, String> {
        use serde_json::json;
        use thrum_sim3d::{RayMode, Vector3};

        let mut hits = Vec::new();
        let mut samples = Vec::new();
        for [x, z] in [
            [-24.0, 0.0],
            [-39.5, 0.5],
            [-7.5, 0.5],
            [0.0, -4.25],
            [512.25, -4.25],
        ] {
            let query = self
                .valley
                .ground_height(x, z)
                .map_err(|error| error.to_string())?;
            let start = Vector3::new(
                Number::literal(x),
                Number::from_i32(600),
                Number::literal(z),
            );
            let motion = Vector3::new(Number::ZERO, Number::from_i32(-700), Number::ZERO);
            self.valley
                .collision()
                .ray(start, motion, 1, RayMode::First, &mut hits)
                .map_err(|error| error.to_string())?;
            let ray = hits
                .first()
                .map(|hit| (f32::from_bits(hit.hit.point.y.to_bits()), hit.id.triangle));
            samples.push(json!([x, z, query, ray]));
        }
        Ok(json!(samples))
    }

    pub(crate) fn draw(&self) -> Option<serde_json::Value> {
        let stats = self.stats.lock().ok()?;
        let publication = self.valley.publication();
        if stats.drawn_manifest_hash != Some(publication.manifest) {
            return None;
        }
        let mut tiles = [0_u32; 3];
        let mut triangles = 0;
        // Submitted surfaces by the shading path their bound products select.
        let mut neutral = 0_u32;
        let mut detailed = 0_u32;
        let strength = self
            .valley
            .binding
            .detail_normal
            .as_ref()
            .map_or(0.0, |detail| detail.strength);
        for lod in &stats.mesh_lods {
            if lod.visible {
                *tiles.get_mut(lod.level)? += 1;
                triangles += lod.triangles;
                let placement = self.valley.placement_index(lod.surface, lod.level)?;
                if stats
                    .drawn_placements
                    .get(placement)?
                    .detail_normal
                    .is_some()
                    && strength > 0.0
                {
                    detailed += 1;
                } else {
                    neutral += 1;
                }
            }
        }
        let detail_product = stats
            .drawn_placements
            .iter()
            .find_map(|placed| placed.detail_normal)
            .map(|(hash, profile)| [hash.to_hex(), profile.name().to_owned()]);
        let selected = stats
            .mesh_lods
            .iter()
            .filter(|lod| lod.visible)
            .map(|lod| [lod.surface, lod.level, usize::from(lod.history_valid)])
            .collect::<Vec<_>>();
        let mut bank_kit_products = serde_json::Map::new();
        if let Some(kit) = &self.valley.binding.bank_kit {
            let base = self.valley.tile_placement_count();
            for (offset, prop) in kit.placements.iter().enumerate() {
                if let Some(drawn) = stats.drawn_placements.get(base + offset) {
                    triangles += prop.triangles;
                    if bank_kit_products.contains_key(&prop.role) {
                        continue;
                    }
                    bank_kit_products.insert(
                        prop.role.clone(),
                        serde_json::json!({
                            "mesh": drawn.mesh.to_hex(),
                            "base_colour": drawn.base_colour.to_hex(),
                            "detail_normal": drawn.detail_normal.map(|(h, p)| [h.to_hex(), p.name().to_owned()]),
                            "delivery_root": kit.delivery_root,
                        }),
                    );
                }
            }
        }
        Some(serde_json::json!({
            "root": publication.manifest.to_hex(),
            "material_detail": self.detail.as_ref().and_then(MaterialReload::accepted),
            "generation": publication.generation,
            "submitted_frames": stats.submitted_frames,
            "tiles_by_level": tiles,
            "triangles": triangles,
            "selected": selected,
            "uploaded_bytes": stats.last_frame_copy_bytes + stats.mesh_lod_history_upload_bytes,
            "staged_copy_bytes": stats.last_frame_copy_bytes,
            "lod_history_upload_bytes": stats.mesh_lod_history_upload_bytes,
            "mesh_bytes": stats.mesh_buffer_bytes,
            "material_bytes": stats.mesh_lod_material_bytes,
            "staging_bytes": stats.staging_peak_bytes,
            "cpu_meshlet_ranges_bytes": stats.staged_mesh_table_bytes,
            "upload_total": stats.swaps.last()?.uploaded_bytes,
            "texture_profile": stats.swaps.last()?.texture_profile.map(thrum_asset::Profile::name),
            "material_samples": self.valley.material_samples(),
            "shading_paths": {"forward": neutral, "forward_detail": detailed},
            "detail_normal": detail_product,
            "resident_detail_bytes": stats.resident_detail_bytes,
            "bank_kit_products": bank_kit_products,
        }))
    }
}
