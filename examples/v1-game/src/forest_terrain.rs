//! One pinned forest valley binding shared by the cooked draw and fixed collision.

use std::{collections::BTreeMap, fmt};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use thrum_asset::{ContentHash, Head};
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
use thrum_asset_gpu::MaterialReload;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, MaterialHook, MeshLod, MeshPlacement,
};
use thrum_core::profile::Number;
use thrum_sim3d::{FixedLevel, Heightfield, PieceBuilder};

use crate::SceneCamera;

const DETAIL_SOURCE: &str = include_str!("../assets/forest-terrain/surface.wgsl");
const DETAIL_NAME: &str = "forest surface detail";

/// The pinned patch set, fine collision and saved views of the bounded valley.
pub struct ForestValley {
    binding: Binding,
    level: FixedLevel,
    head: Head,
}

#[derive(Deserialize)]
struct Binding {
    schema: u32,
    ground_sha256: String,
    material_detail_sha256: Option<String>,
    #[serde(default)]
    detail_normal: Option<DetailNormal>,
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
struct Tile {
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
        let field = Heightfield::decode(ground).map_err(fault)?;
        let piece = PieceBuilder::default()
            .heightfield(0, field)
            .map_err(fault)?;
        let level = FixedLevel::assemble(&[piece]);
        Ok(Self {
            binding,
            level,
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

    /// Prepare all tile levels for the one pinned publication.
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
                    placement = placement
                        .detail_normal(&detail.texture)
                        .detail_relief(detail.metres_per_repeat, detail.strength);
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

fn fault(error: impl fmt::Display) -> ForestValleyError {
    ForestValleyError(error.to_string())
}

pub(crate) struct LoadedForest {
    pub(crate) valley: ForestValley,
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) detail: Option<MaterialReload>,
    pub(crate) stats: std::sync::Arc<std::sync::Mutex<thrum_asset_gpu::CookedStats>>,
}

impl LoadedForest {
    pub(crate) fn new(valley: ForestValley, assets: &CookedAssets) -> Self {
        Self {
            #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
            detail: valley
                .binding
                .material_detail_sha256
                .as_ref()
                .map(|_| assets.material()),
            valley,
            stats: assets.stats(),
        }
    }

    pub(crate) fn walk_eye(&self, mut eye: [f32; 3]) -> Result<[f32; 3], String> {
        // Only a fully drawn publication admits a routed walk on its collision.
        let stats = self.stats.lock().map_err(|error| error.to_string())?;
        if stats.drawn_manifest_hash != Some(self.valley.publication().manifest) {
            return Err("forest walk needs the pinned terrain resident".into());
        }
        drop(stats);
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
        }))
    }
}
