//! Directional L1 spherical-harmonics lightmap baking, chart-isolated denoising, dilation,
//! per-chart mip chains, and validated binary product encoding/decoding.
//!
//! Two charts that meet on one continuous surface never read each other, so the join is invisible
//! only if each chart alone arrives at the light on the shared edge. The denoiser therefore fits
//! a plane to each neighbourhood instead of averaging it: an average at a chart edge sees one side
//! only and leans towards the chart's interior wherever the light is changing.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "atlas dimensions, chart indices, and clamped texel coordinates fit in u32/isize/usize"
)]

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;
use thrum_asset::lightmap_layout::{Atlas, Chart, LightmapLayout};

use crate::BakeError;
use crate::coverage::CoverageRecord;
use crate::eligibility::evaluate_eligibility;
use crate::geometry::{BakeSceneSpec, SnapshotGeometry, TraceScratch};
use crate::transport::{
    ShL1, SnapshotLightSources, is_enclosed_by_back_faces, trace_surface_paths,
};

/// Binary magic header for a published directional lightmap product (`THRLMP01`).
pub const LIGHTMAP_PRODUCT_MAGIC: [u8; 8] = *b"THRLMP01";
/// Current schema version for [`LightmapProductMeta`].
pub const LIGHTMAP_PRODUCT_SCHEMA_VERSION: u32 = 1;

const NO_CHART: u32 = u32::MAX;
/// Texels from a chart's edge within which the denoiser's window is one-sided.
const EDGE_BAND: isize = 2;
/// How many times more paths a texel in that band gets. The plane fit leans on these texels to
/// reach the edge, which doubles the noise they carry just where two charts meet. Four times the
/// paths takes it back out.
const EDGE_PATH_MULTIPLIER: u32 = 4;
const CHANNELS_PER_TEXEL: usize = 12;

/// Metadata stored in the header section of a directional lightmap product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightmapProductMeta {
    /// Schema version (must equal [`LIGHTMAP_PRODUCT_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded BLAKE3 lighting revision this product is bound to.
    pub lighting_revision: String,
    /// Hex-encoded BLAKE3 content hash of the `THRLML01` lightmap layout product.
    pub layout_hash: String,
    /// Path samples requested for each covered texel. Texels near a chart edge trace more.
    pub samples_per_texel: u32,
    /// Maximum diffuse bounce depth.
    pub max_bounces: u32,
    /// Whether chart-isolated denoising was applied.
    pub denoised: bool,
    /// Total covered texels traced across all atlases.
    pub total_texels_traced: u64,
    /// Total path samples traced across all covered texels.
    pub total_samples_traced: u64,
    /// Total ray queries executed (closest-hit + segment visibility).
    pub total_rays_traced: u64,
    /// WP2 coverage record stating which sources and diffuse terms this product holds.
    pub coverage: CoverageRecord,
    /// Atlas dimensions and mip-level counts matching the layout.
    pub atlases: Vec<BakedAtlasDesc>,
}

/// Dimensions and mip-level count of one baked atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakedAtlasDesc {
    /// Level-0 width in texels.
    pub width: u32,
    /// Level-0 height in texels.
    pub height: u32,
    /// Number of mip levels stored (`1..=max_levels`).
    pub levels: u32,
}

/// One mip level of a baked directional L1 SH lightmap atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedMipLevel {
    /// Width in texels at this mip level.
    pub width: u32,
    /// Height in texels at this mip level.
    pub height: u32,
    /// Row-major `width * height` directional L1 SH texels.
    pub texels: Vec<ShL1>,
}

/// One baked atlas and its chart-isolated mip chain.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedAtlas {
    /// Level-0 width in texels.
    pub width: u32,
    /// Level-0 height in texels.
    pub height: u32,
    /// Mip levels `0..levels`, each chart-isolated for charts whose `levels > level`.
    pub mips: Vec<BakedMipLevel>,
}

/// Decoded directional lightmap product with its metadata, coverage record, and SH atlases.
#[derive(Clone, Debug, PartialEq)]
pub struct LightmapProduct {
    /// Product metadata and WP2 coverage record.
    pub meta: LightmapProductMeta,
    /// Baked directional L1 SH atlases.
    pub atlases: Vec<BakedAtlas>,
}

impl LightmapProduct {
    /// Encode this product into a compact, self-describing binary payload (`THRLMP01`).
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] if metadata serialization fails.
    pub fn to_bytes(&self) -> Result<Vec<u8>, BakeError> {
        let meta_bytes = serde_json::to_vec(&self.meta)?;
        let meta_len = u32::try_from(meta_bytes.len())
            .map_err(|_| BakeError::InvalidInput("lightmap metadata exceeds u32 length"))?;
        let total_texels: usize = self
            .atlases
            .iter()
            .flat_map(|a| a.mips.iter())
            .map(|m| m.texels.len())
            .sum();
        let mut out = Vec::with_capacity(
            LIGHTMAP_PRODUCT_MAGIC.len() + 4 + meta_bytes.len() + total_texels * 48,
        );
        out.extend_from_slice(&LIGHTMAP_PRODUCT_MAGIC);
        out.extend_from_slice(&meta_len.to_le_bytes());
        out.extend_from_slice(&meta_bytes);
        for atlas in &self.atlases {
            for mip in &atlas.mips {
                for texel in &mip.texels {
                    for band in &texel.c {
                        for &ch in band {
                            out.extend_from_slice(&ch.to_le_bytes());
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// Decode and validate a directional lightmap product from binary bytes.
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] or [`BakeError::Serialization`] on malformed data.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BakeError> {
        if bytes.len() < 12 || bytes[..8] != LIGHTMAP_PRODUCT_MAGIC {
            return Err(BakeError::InvalidInput("invalid lightmap product magic"));
        }
        let meta_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let meta_end = 12usize
            .checked_add(meta_len)
            .ok_or(BakeError::InvalidInput("lightmap metadata length overflow"))?;
        if meta_end > bytes.len() {
            return Err(BakeError::InvalidInput("truncated lightmap metadata"));
        }
        let meta: LightmapProductMeta = serde_json::from_slice(&bytes[12..meta_end])?;
        if meta.schema_version != LIGHTMAP_PRODUCT_SCHEMA_VERSION {
            return Err(BakeError::InvalidInput(
                "unsupported lightmap product schema_version",
            ));
        }
        meta.coverage.validate()?;

        let mut cursor = meta_end;
        let mut atlases = Vec::with_capacity(meta.atlases.len());
        for desc in &meta.atlases {
            let mut mips = Vec::with_capacity(desc.levels as usize);
            for level in 0..desc.levels {
                let w = (desc.width >> level).max(1);
                let h = (desc.height >> level).max(1);
                let count = (w as usize) * (h as usize);
                let byte_len = count
                    .checked_mul(48)
                    .ok_or(BakeError::InvalidInput("lightmap mip size overflow"))?;
                let end = cursor
                    .checked_add(byte_len)
                    .ok_or(BakeError::InvalidInput("lightmap payload overflow"))?;
                if end > bytes.len() {
                    return Err(BakeError::InvalidInput("truncated lightmap texel data"));
                }
                let slice = &bytes[cursor..end];
                let mut texels = Vec::with_capacity(count);
                for chunk in slice.as_chunks::<48>().0 {
                    let mut c = [[0.0f32; 3]; 4];
                    for (band, dst_band) in c.iter_mut().enumerate() {
                        for (ch, dst) in dst_band.iter_mut().enumerate() {
                            let off = (band * 3 + ch) * 4;
                            *dst = f32::from_le_bytes([
                                chunk[off],
                                chunk[off + 1],
                                chunk[off + 2],
                                chunk[off + 3],
                            ]);
                        }
                    }
                    texels.push(ShL1 { c });
                }
                cursor = end;
                mips.push(BakedMipLevel {
                    width: w,
                    height: h,
                    texels,
                });
            }
            atlases.push(BakedAtlas {
                width: desc.width,
                height: desc.height,
                mips,
            });
        }
        if cursor != bytes.len() {
            return Err(BakeError::InvalidInput(
                "trailing bytes in lightmap product",
            ));
        }
        Ok(Self { meta, atlases })
    }

    /// Bilinearly sample the directional L1 SH coefficients from `atlas` at mip `level` and
    /// normalized lightmap coordinates `uv` in `[0, 1]`.
    #[must_use]
    pub fn sample_sh_bilinear(&self, atlas: usize, level: usize, uv: [f32; 2]) -> ShL1 {
        let Some(baked_atlas) = self.atlases.get(atlas) else {
            return ShL1::ZERO;
        };
        let Some(mip) = baked_atlas.mips.get(level) else {
            return ShL1::ZERO;
        };
        let w = mip.width as usize;
        let h = mip.height as usize;
        if w == 0 || h == 0 {
            return ShL1::ZERO;
        }
        let fx = (f64::from(uv[0]) * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
        let fy = (f64::from(uv[1]) * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let tx = (fx - x0 as f64) as f32;
        let ty = (fy - y0 as f64) as f32;

        let s00 = mip.texels[y0 * w + x0];
        let s10 = mip.texels[y0 * w + x1];
        let s01 = mip.texels[y1 * w + x0];
        let s11 = mip.texels[y1 * w + x1];

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;

        let mut out = ShL1::ZERO;
        for band in 0..4 {
            for ch in 0..3 {
                out.c[band][ch] = s00.c[band][ch] * w00
                    + s10.c[band][ch] * w10
                    + s01.c[band][ch] * w01
                    + s11.c[band][ch] * w11;
            }
        }
        out
    }

    /// Sample directional diffuse irradiance (`W / m^2`, linear RGB) for `shading_normal` at `uv`.
    #[must_use]
    pub fn sample_irradiance(
        &self,
        atlas: usize,
        level: usize,
        uv: [f32; 2],
        shading_normal: DVec3,
    ) -> [f32; 3] {
        self.sample_sh_bilinear(atlas, level, uv)
            .evaluate_irradiance(shading_normal)
    }

    /// Resolve an instance triangle hit `(instance_id, triangle_index, barycentric [u, v])`
    /// through `layout` and sample its directional irradiance at mip `level` for `shading_normal`.
    #[must_use]
    pub fn sample_hit_irradiance(
        &self,
        layout: &LightmapLayout<'_>,
        instance_id: &str,
        triangle_index: usize,
        barycentric: [f64; 2],
        level: usize,
        shading_normal: DVec3,
    ) -> Option<[f32; 3]> {
        let inst = layout.instances().find(|i| i.id == instance_id)?;
        let chart_idx = *inst.triangle_charts.get(triangle_index)? as usize;
        let chart = layout.charts().get(chart_idx)?;
        let c0 = inst.corners.get(triangle_index * 3)?;
        let c1 = inst.corners.get(triangle_index * 3 + 1)?;
        let c2 = inst.corners.get(triangle_index * 3 + 2)?;
        let u = barycentric[0];
        let v = barycentric[1];
        let w = 1.0 - u - v;
        let lm_uv = [
            (f64::from(c0[0]) * w + f64::from(c1[0]) * u + f64::from(c2[0]) * v) as f32,
            (f64::from(c0[1]) * w + f64::from(c1[1]) * u + f64::from(c2[1]) * v) as f32,
        ];
        let max_level = chart.levels.saturating_sub(1) as usize;
        Some(self.sample_irradiance(
            chart.atlas as usize,
            level.min(max_level),
            lm_uv,
            shading_normal,
        ))
    }
}

#[derive(Clone, Debug)]
struct TexelSampleSite {
    world_pos: DVec3,
    /// Offset from the texel centre, in texels.
    offset: DVec2,
    geo_normal: DVec3,
}

#[derive(Clone, Debug)]
struct TexelWorkItem {
    atlas_index: usize,
    texel_index: usize,
    receiver_id: String,
    sites: Vec<TexelSampleSite>,
    paths: u32,
}

struct AtlasWorkState {
    width: u32,
    height: u32,
    levels: u32,
    owner: Vec<u32>,
    covered: Vec<bool>,
    positions: Vec<DVec3>,
    normals: Vec<DVec3>,
    offsets: Vec<DVec2>,
    sh: Vec<ShL1>,
}

/// Stateful, chunk-stepping directional lightmap baker that builds per-mesh BLASes, the instance
/// TLAS, and reusable traversal scratch once per snapshot and traces in bounded chunks.
pub struct LightmapBakeSession {
    scene_id: String,
    lighting_revision: String,
    layout_hash: String,
    samples_per_texel: u32,
    max_bounces: u32,
    denoise: bool,
    seed: u64,
    geometry: SnapshotGeometry,
    sources: SnapshotLightSources,
    coverage: CoverageRecord,
    charts: Vec<Chart>,
    atlases: Vec<AtlasWorkState>,
    work_items: Vec<TexelWorkItem>,
    next_item: usize,
    total_samples_traced: u64,
    scratch: TraceScratch,
}

impl LightmapBakeSession {
    /// Prepare a bake session from a decoded [`BakeSceneSpec`], verified snapshot blobs, and the
    /// job's `lighting_revision`.
    ///
    /// Builds all per-mesh BLASes and the instance TLAS up front; missing or malformed geometry or
    /// layout fails immediately without publishing.
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] if geometry, layout, or eligibility declarations fail
    /// validation.
    pub fn prepare(
        spec: &BakeSceneSpec,
        snapshot_blobs: &BTreeMap<String, Vec<u8>>,
        lighting_revision: ContentHash,
    ) -> Result<Self, BakeError> {
        let geometry = SnapshotGeometry::build(spec, snapshot_blobs)?;
        let sources = SnapshotLightSources::build(spec, &geometry);

        let mut decl = spec.lighting_decl.clone();
        decl.lighting_revision = lighting_revision.to_hex();
        let coverage = evaluate_eligibility(&decl)?;

        let layout_path = spec
            .lightmap_layout_blob
            .as_deref()
            .ok_or(BakeError::InvalidInput(
                "lightmap bake requires lightmap_layout_blob in scene spec",
            ))?;
        let layout_bytes = snapshot_blobs
            .get(layout_path)
            .ok_or(BakeError::InvalidInput(
                "missing lightmap layout blob in snapshot",
            ))?;
        let layout_hash = ContentHash::of(layout_bytes).to_hex();
        let layout = LightmapLayout::open(layout_bytes)
            .map_err(|_| BakeError::InvalidInput("malformed lightmap layout blob in snapshot"))?;

        let charts = layout.charts().to_vec();
        let mut atlases: Vec<AtlasWorkState> = layout
            .atlases()
            .iter()
            .map(
                |&Atlas {
                     width,
                     height,
                     levels,
                     ..
                 }| {
                    let count = (width as usize) * (height as usize);
                    AtlasWorkState {
                        width,
                        height,
                        levels,
                        owner: vec![NO_CHART; count],
                        covered: vec![false; count],
                        positions: vec![DVec3::ZERO; count],
                        normals: vec![DVec3::Y; count],
                        offsets: vec![DVec2::ZERO; count],
                        sh: vec![ShL1::ZERO; count],
                    }
                },
            )
            .collect();

        // Populate chart ownership in every atlas allocation.
        for (chart_idx, chart) in charts.iter().enumerate() {
            let atlas = &mut atlases[chart.atlas as usize];
            let w = atlas.width as usize;
            let [x, y, cw, ch] = chart.allocation.map(|v| v as usize);
            for row in y..y + ch {
                atlas.owner[row * w + x..row * w + x + cw].fill(chart_idx as u32);
            }
        }

        // Map instance ID -> SnapshotInstance index so we can evaluate world positions & normals.
        let inst_by_id: BTreeMap<&str, usize> = geometry
            .instances()
            .iter()
            .enumerate()
            .map(|(i, inst)| (inst.id.as_str(), i))
            .collect();

        // Collect per-texel valid in-triangle sample sites without ever extrapolating past
        // triangle edges (preventing wall/partition light leaks).
        let mut per_atlas_sites: Vec<BTreeMap<usize, (String, Vec<TexelSampleSite>)>> =
            vec![BTreeMap::new(); atlases.len()];

        for laid_out in layout.instances() {
            let &snap_inst_idx = inst_by_id.get(laid_out.id).ok_or(BakeError::InvalidInput(
                "lightmap layout references unknown scene instance",
            ))?;
            let snap_inst = &geometry.instances()[snap_inst_idx];
            let mesh = &geometry.meshes()[snap_inst.mesh_index];
            if laid_out.triangle_charts.len() != mesh.triangle_count() {
                return Err(BakeError::InvalidInput(
                    "lightmap layout triangle count does not match snapshot mesh",
                ));
            }
            for (tri_idx, &chart_u32) in laid_out.triangle_charts.iter().enumerate() {
                let chart = charts[chart_u32 as usize];
                let atlas_idx = chart.atlas as usize;
                let atlas_w = atlases[atlas_idx].width;
                let atlas_h = atlases[atlas_idx].height;
                let dims = DVec2::new(f64::from(atlas_w), f64::from(atlas_h));
                let tri_uv: [DVec2; 3] = std::array::from_fn(|k| {
                    let [u, v] = laid_out.corners[tri_idx * 3 + k];
                    DVec2::new(f64::from(u), f64::from(v)) * dims
                });

                let [lp0, lp1, lp2] = mesh.triangle_positions(tri_idx);
                let wp0 = snap_inst.world_from_local.transform_point3(lp0);
                let wp1 = snap_inst.world_from_local.transform_point3(lp1);
                let wp2 = snap_inst.world_from_local.transform_point3(lp2);
                let mut geo_n = (wp1 - wp0).cross(wp2 - wp0).normalize_or(DVec3::Y);
                if snap_inst.flips_winding {
                    geo_n = -geo_n;
                }

                let rect = chart.allocation;
                let lo = tri_uv[0].min(tri_uv[1]).min(tri_uv[2]).floor();
                let hi = tri_uv[0].max(tri_uv[1]).max(tri_uv[2]).ceil();
                let x0 = (lo.x.max(0.0) as u32).max(rect[0]);
                let y0 = (lo.y.max(0.0) as u32).max(rect[1]);
                let x1 = (hi.x as u32).min(rect[0] + rect[2]);
                let y1 = (hi.y as u32).min(rect[1] + rect[3]);

                for ty in y0..y1 {
                    for tx in x0..x1 {
                        if !texel_overlaps(f64::from(tx), f64::from(ty), &tri_uv) {
                            continue;
                        }
                        let texel_idx = (ty as usize) * (atlas_w as usize) + (tx as usize);
                        let entry = per_atlas_sites[atlas_idx]
                            .entry(texel_idx)
                            .or_insert_with(|| (laid_out.id.to_owned(), Vec::new()));

                        // Test 2x2 stratified sub-texel centers strictly inside the triangle.
                        let mut added_strict = false;
                        for sy in [0.25, 0.75] {
                            for sx in [0.25, 0.75] {
                                let p = DVec2::new(f64::from(tx) + sx, f64::from(ty) + sy);
                                if let Some((b1, b2)) = barycentric_2d_inside(p, &tri_uv) {
                                    let b0 = 1.0 - b1 - b2;
                                    let wp = wp0 * b0 + wp1 * b1 + wp2 * b2;
                                    entry.1.push(TexelSampleSite {
                                        world_pos: wp,
                                        offset: DVec2::new(sx, sy) - 0.5,
                                        geo_normal: geo_n,
                                    });
                                    added_strict = true;
                                }
                            }
                        }
                        if !added_strict {
                            // Border sliver texel: clamp texel center to closest point inside the
                            // triangle rather than extrapolating past the edge.
                            let center = DVec2::new(f64::from(tx) + 0.5, f64::from(ty) + 0.5);
                            let (b1, b2) = closest_barycentric_2d(center, &tri_uv);
                            let b0 = 1.0 - b1 - b2;
                            let wp = wp0 * b0 + wp1 * b1 + wp2 * b2;
                            let uv = tri_uv[0] * b0 + tri_uv[1] * b1 + tri_uv[2] * b2;
                            entry.1.push(TexelSampleSite {
                                world_pos: wp,
                                offset: uv - center,
                                geo_normal: geo_n,
                            });
                        }
                    }
                }
            }
        }

        let samples_per_texel = spec.bake_settings.samples_per_texel.max(1);
        let mut work_items = Vec::new();
        for (atlas_idx, map) in per_atlas_sites.into_iter().enumerate() {
            let state = &atlases[atlas_idx];
            let traced: BTreeSet<usize> = map.keys().copied().collect();
            for (texel_idx, (receiver_id, sites)) in map {
                let near_edge = is_near_chart_edge(state, &traced, texel_idx);
                work_items.push(TexelWorkItem {
                    atlas_index: atlas_idx,
                    texel_index: texel_idx,
                    receiver_id,
                    sites,
                    paths: if near_edge {
                        samples_per_texel.saturating_mul(EDGE_PATH_MULTIPLIER)
                    } else {
                        samples_per_texel
                    },
                });
            }
        }

        Ok(Self {
            scene_id: spec.scene_id.clone(),
            lighting_revision: lighting_revision.to_hex(),
            layout_hash,
            samples_per_texel,
            max_bounces: spec.bake_settings.max_bounces,
            denoise: spec.bake_settings.denoise,
            seed: spec.bake_settings.seed,
            geometry,
            sources,
            coverage,
            charts,
            atlases,
            work_items,
            next_item: 0,
            total_samples_traced: 0,
            scratch: TraceScratch::new(),
        })
    }

    /// Total number of covered texels to trace across all atlases.
    #[must_use]
    pub fn total_texels(&self) -> usize {
        self.work_items.len()
    }

    /// Number of texels traced so far.
    #[must_use]
    pub fn completed_texels(&self) -> usize {
        self.next_item
    }

    /// True once every covered texel has been traced.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.next_item >= self.work_items.len()
    }

    /// Number of ray queries executed so far through the reused traversal scratch.
    #[must_use]
    pub fn rays_traced(&self) -> u64 {
        self.scratch.rays_traced()
    }

    /// Trace up to `max_texels` covered texels using the shared snapshot BVH and reusable scratch.
    ///
    /// Returns the number of texels traced in this chunk (`0` when already complete).
    pub fn trace_chunk(&mut self, max_texels: usize) -> usize {
        if self.next_item >= self.work_items.len() || max_texels == 0 {
            return 0;
        }
        let end = (self.next_item + max_texels).min(self.work_items.len());
        let mut traced = 0usize;
        for idx in self.next_item..end {
            let item = &self.work_items[idx];
            // Light reaching a point inside a solid is never seen. Leaving those points out stops
            // their black from bleeding out around the foot of whatever stands on the surface.
            let geometry = &self.geometry;
            let scratch = &mut self.scratch;
            let open_sites: Vec<&TexelSampleSite> = item
                .sites
                .iter()
                .filter(|s| {
                    !is_enclosed_by_back_faces(geometry, s.world_pos, s.geo_normal, scratch)
                })
                .collect();
            traced += 1;
            if open_sites.is_empty() {
                continue;
            }

            // Distribute the texel's paths across its open sites, which anti-aliases contact edges.
            let total_spp = item.paths;
            let site_count = open_sites.len() as u32;
            let mut sh = ShL1::ZERO;
            let mut position = DVec3::ZERO;
            let mut normal = DVec3::ZERO;
            let mut offset = DVec2::ZERO;
            // Unrelated paths in each texel keep the error free of any pattern the denoiser would
            // carry through, which paths shared between texels leave as broad stains.
            let texel_seed = mix_seed(
                self.seed,
                ((item.atlas_index as u64) << 40) ^ (item.texel_index as u64),
            );
            let mut first_path = 0;
            for (site_idx, site) in open_sites.into_iter().enumerate() {
                let site_samples =
                    total_spp / site_count + u32::from((site_idx as u32) < total_spp % site_count);
                if site_samples == 0 {
                    continue;
                }
                let res = trace_surface_paths(
                    &self.geometry,
                    &self.sources,
                    Some(&self.coverage),
                    &item.receiver_id,
                    site.world_pos,
                    site.geo_normal,
                    first_path..first_path + site_samples,
                    self.max_bounces,
                    texel_seed,
                    &mut self.scratch,
                );
                first_path += site_samples;
                let weight = f64::from(site_samples) / f64::from(total_spp);
                sh.add_assign(res.total_sh.scale(weight as f32));
                position += site.world_pos * weight;
                normal += site.geo_normal * weight;
                offset += site.offset * weight;
                self.total_samples_traced += u64::from(site_samples);
            }

            let atlas = &mut self.atlases[item.atlas_index];
            atlas.covered[item.texel_index] = true;
            atlas.sh[item.texel_index] = sh;
            atlas.positions[item.texel_index] = position;
            atlas.normals[item.texel_index] = normal.normalize_or(DVec3::Y);
            atlas.offsets[item.texel_index] = offset;
        }
        self.next_item = end;
        traced
    }

    /// Finalize the traced atlases: apply chart-isolated denoising (if enabled),
    /// chart-isolated padding dilation, and per-chart mip chains.
    #[must_use]
    pub fn finish(self) -> LightmapProduct {
        let mut atlas_descs = Vec::with_capacity(self.atlases.len());
        let mut baked_atlases = Vec::with_capacity(self.atlases.len());

        for mut state in self.atlases {
            if self.denoise {
                (state.sh, state.covered) = denoise_atlas_chart_isolated(
                    &TracedTexels {
                        width: state.width as usize,
                        height: state.height as usize,
                        owner: &state.owner,
                        covered: &state.covered,
                        positions: &state.positions,
                        normals: &state.normals,
                        offsets: &state.offsets,
                    },
                    self.samples_per_texel,
                    &state.sh,
                );
            }
            let mips = build_chart_isolated_mip_chain(
                state.width,
                state.height,
                state.levels,
                &self.charts,
                &state.owner,
                &state.covered,
                &state.sh,
            );
            atlas_descs.push(BakedAtlasDesc {
                width: state.width,
                height: state.height,
                levels: state.levels,
            });
            baked_atlases.push(BakedAtlas {
                width: state.width,
                height: state.height,
                mips,
            });
        }

        LightmapProduct {
            meta: LightmapProductMeta {
                schema_version: LIGHTMAP_PRODUCT_SCHEMA_VERSION,
                scene_id: self.scene_id,
                lighting_revision: self.lighting_revision,
                layout_hash: self.layout_hash,
                samples_per_texel: self.samples_per_texel,
                max_bounces: self.max_bounces,
                denoised: self.denoise,
                total_texels_traced: self.work_items.len() as u64,
                total_samples_traced: self.total_samples_traced,
                total_rays_traced: self.scratch.rays_traced(),
                coverage: self.coverage,
                atlases: atlas_descs,
            },
            atlases: baked_atlases,
        }
    }
}

/// Whether a texel lies within [`EDGE_BAND`] of one its own chart has no surface in.
fn is_near_chart_edge(atlas: &AtlasWorkState, traced: &BTreeSet<usize>, texel: usize) -> bool {
    let width = atlas.width as usize;
    let (x, y) = (texel % width, texel / width);
    (-EDGE_BAND..=EDGE_BAND)
        .flat_map(|dy| (-EDGE_BAND..=EDGE_BAND).map(move |dx| (dx, dy)))
        .any(|(dx, dy)| {
            let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                return true;
            };
            let neighbour = ny * width + nx;
            nx >= width
                || atlas.owner.get(neighbour) != Some(&atlas.owner[texel])
                || !traced.contains(&neighbour)
        })
}

/// What the tracer knows about each texel of one atlas, row by row.
#[derive(Clone, Copy, Debug)]
pub struct TracedTexels<'a> {
    /// Atlas width in texels.
    pub width: usize,
    /// Atlas height in texels.
    pub height: usize,
    /// Chart whose allocation holds each texel (`u32::MAX` for none).
    pub owner: &'a [u32],
    /// Whether light was traced for the texel.
    pub covered: &'a [bool],
    /// Mean world position the texel's light was traced from.
    pub positions: &'a [DVec3],
    /// Mean surface normal at those positions.
    pub normals: &'a [DVec3],
    /// Mean offset of those positions from the texel centre, in texels. It isn't zero where the
    /// surface covers only part of the texel.
    pub offsets: &'a [DVec2],
}

/// Edge-preserving denoiser operating strictly inside each chart, returning the filtered texels
/// and which of them now hold light.
///
/// Each texel becomes the value at its own centre of a plane fitted to its neighbourhood, weighted
/// by distance, normal and similarity in brightness. The fit also reaches one texel past the
/// traced ones, into the chart's padding, because bilinear sampling at a chart edge reads it. The
/// brightness weight tightens as `samples_per_texel` grows and the noise it must see past shrinks.
///
/// A texel with `owner[idx] == c` only ever reads neighbours with `owner[nb] == c && covered[nb]`,
/// so changing any texel belonging to an adjacent chart leaves this chart bit-for-bit identical.
#[must_use]
pub fn denoise_atlas_chart_isolated(
    texels: &TracedTexels<'_>,
    samples_per_texel: u32,
    input: &[ShL1],
) -> (Vec<ShL1>, Vec<bool>) {
    let mut output = input.to_vec();
    let mut filled = texels.covered.to_vec();
    let range_sigma = (4.0 / f64::from(samples_per_texel.max(1)).sqrt()).clamp(0.1, 0.5);

    for y in 0..texels.height {
        for x in 0..texels.width {
            let idx = y * texels.width + x;
            if texels.owner[idx] == NO_CHART {
                continue;
            }
            let anchor = if texels.covered[idx] {
                Some((x, y))
            } else {
                nearest_covered_neighbour(texels, input, x, y)
            };
            if let Some(anchor) = anchor
                && let Some(sh) = fit_plane_at_texel(texels, input, (x, y), anchor, range_sigma)
            {
                output[idx] = sh;
                filled[idx] = true;
            }
        }
    }
    (output, filled)
}

/// Covered texel of the same chart beside `(x, y)`: the darkest that shares an edge, or failing that
/// the darkest at a corner.
///
/// A straight chart edge offers one that shares an edge. Several meet only where hidden surface
/// turns a corner, such as under the end of a wall with light on one side and shade on the other.
/// Following the lit side there would leak a spot of light into the shade, while following the
/// shaded side reads as contact shadow.
fn nearest_covered_neighbour(
    texels: &TracedTexels<'_>,
    input: &[ShL1],
    x: usize,
    y: usize,
) -> Option<(usize, usize)> {
    const SHARING_AN_EDGE: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    const AT_A_CORNER: [(isize, isize); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
    let chart = texels.owner[y * texels.width + x];
    let darkest = |around: [(isize, isize); 4]| {
        around
            .into_iter()
            .filter_map(|(dx, dy)| {
                let nx = x.checked_add_signed(dx).filter(|&v| v < texels.width)?;
                let ny = y.checked_add_signed(dy).filter(|&v| v < texels.height)?;
                let nidx = ny * texels.width + nx;
                (texels.owner[nidx] == chart && texels.covered[nidx])
                    .then(|| (sh_luma(input[nidx]), (nx, ny)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, texel)| texel)
    };
    darkest(SHARING_AN_EDGE).or_else(|| darkest(AT_A_CORNER))
}

/// Fit a plane to the covered texels around `anchor` and read it at the centre of `target`.
fn fit_plane_at_texel(
    texels: &TracedTexels<'_>,
    input: &[ShL1],
    target: (usize, usize),
    anchor: (usize, usize),
    range_sigma: f64,
) -> Option<ShL1> {
    const RADIUS: usize = 3;
    const SPATIAL_VARIANCE: f64 = 2.0;
    /// Texels squared added to the spread of the neighbourhood, so a neighbourhood one texel wide
    /// falls back to an average instead of an arbitrary slope.
    const SLOPE_REGULARISATION: f64 = 0.01;

    let a_idx = anchor.1 * texels.width + anchor.0;
    let chart = texels.owner[a_idx];
    let (p_a, n_a) = (texels.positions[a_idx], texels.normals[a_idx]);
    let l_a = sh_luma(input[a_idx]);
    let centre = DVec2::new(target.0 as f64, target.1 as f64);

    let mut gathered = [(0usize, 0.0f64, DVec2::ZERO); (2 * RADIUS + 1) * (2 * RADIUS + 1)];
    let mut count = 0;
    let mut weight_sum = 0.0;
    let mut mean = DVec2::ZERO;
    for ny in anchor.1.saturating_sub(RADIUS)..=(anchor.1 + RADIUS).min(texels.height - 1) {
        for nx in anchor.0.saturating_sub(RADIUS)..=(anchor.0 + RADIUS).min(texels.width - 1) {
            let nidx = ny * texels.width + nx;
            if texels.owner[nidx] != chart || !texels.covered[nidx] {
                continue;
            }
            let n_dot = n_a.dot(texels.normals[nidx]);
            if n_dot < 0.85 {
                continue;
            }
            let (dx, dy) = (nx.abs_diff(anchor.0), ny.abs_diff(anchor.1));
            let spatial_d2 = (dx * dx + dy * dy) as f64;
            let pos_d2 = (p_a - texels.positions[nidx]).length_squared();
            let l_n = sh_luma(input[nidx]);
            let rel_diff = (l_n - l_a) / l_a.max(l_n).max(0.05);
            let weight = (-spatial_d2 / (2.0 * SPATIAL_VARIANCE)
                - pos_d2 / 0.5
                - rel_diff * rel_diff / (2.0 * range_sigma * range_sigma))
                .exp()
                * n_dot.powi(8);
            let at = DVec2::new(nx as f64, ny as f64) + texels.offsets[nidx] - centre;
            gathered[count] = (nidx, weight, at);
            count += 1;
            weight_sum += weight;
            mean += at * weight;
        }
    }
    if weight_sum <= 1e-12 {
        return None;
    }
    let gathered = &gathered[..count];
    mean /= weight_sum;
    let (mut xx, mut xy, mut yy) = (SLOPE_REGULARISATION, 0.0, SLOPE_REGULARISATION);
    for &(_, weight, at) in gathered {
        let d = at - mean;
        let w = weight / weight_sum;
        xx += w * d.x * d.x;
        xy += w * d.x * d.y;
        yy += w * d.y * d.y;
    }
    // Reading the fitted plane at the origin is a weighted sum of the inputs whose weights follow
    // from the neighbourhood's shape alone.
    let det = xx * yy - xy * xy;
    let tilt = DVec2::new(xy * mean.y - yy * mean.x, xy * mean.x - xx * mean.y) / det;
    let mut sum = [[0.0f64; 3]; 4];
    let mut ambient_range = [(f64::INFINITY, 0.0f64); 3];
    for &(nidx, weight, at) in gathered {
        let k = weight / weight_sum * (1.0 + tilt.dot(at - mean));
        for (dst_band, src_band) in sum.iter_mut().zip(&input[nidx].c) {
            for (dst, &src) in dst_band.iter_mut().zip(src_band) {
                *dst += f64::from(src) * k;
            }
        }
        for ((lo, hi), &src) in ambient_range.iter_mut().zip(&input[nidx].c[0]) {
            *lo = lo.min(f64::from(src));
            *hi = hi.max(f64::from(src));
        }
    }

    // Where light drops off sharply a plane can run past zero or far above anything traced.
    let mut out = ShL1::ZERO;
    for (ch, (lo, hi)) in ambient_range.into_iter().enumerate() {
        let ambient = sum[0][ch].clamp(lo * 0.5, hi * 1.5);
        let scale = if sum[0][ch] > 1e-12 {
            (ambient / sum[0][ch]).min(1.0)
        } else {
            0.0
        };
        out.c[0][ch] = ambient as f32;
        for (dst_band, src_band) in out.c.iter_mut().zip(&sum).skip(1) {
            dst_band[ch] = (src_band[ch] * scale) as f32;
        }
    }
    Some(out)
}

/// Build a chart-isolated dilated mip chain (`0..levels`) matching `CONTENT-LOOP`'s per-chart
/// mip ownership rule so no chart leaks into another chart across any declared mip level.
#[must_use]
pub fn build_chart_isolated_mip_chain(
    width: u32,
    height: u32,
    levels: u32,
    charts: &[Chart],
    initial_owner: &[u32],
    initial_covered: &[bool],
    level0_sh: &[ShL1],
) -> Vec<BakedMipLevel> {
    let (w, h) = (width as usize, height as usize);
    let mut owner = initial_owner.to_vec();
    let mut covered = initial_covered.to_vec();
    let mut values = vec![0.0f32; w * h * CHANNELS_PER_TEXEL];

    for (idx, &is_cov) in covered.iter().enumerate().take(w * h) {
        if is_cov {
            let arr = level0_sh[idx].to_array();
            let span = idx * CHANNELS_PER_TEXEL..(idx + 1) * CHANNELS_PER_TEXEL;
            values[span].copy_from_slice(&arr);
        }
    }
    dilate_chart_isolated(w, h, &owner, &mut covered, &mut values);

    let mut chain = vec![BakedMipLevel {
        width,
        height,
        texels: unpack_sh_vec(&values),
    }];

    for level in 1..levels {
        let prev_w = (width >> (level - 1)) as usize;
        let nw = (width >> level) as usize;
        let nh = (height >> level) as usize;
        let mut next_owner = vec![NO_CHART; nw * nh];
        let mut next_covered = vec![false; nw * nh];
        let mut next_values = vec![0.0f32; nw * nh * CHANNELS_PER_TEXEL];

        for y in 0..nh {
            for x in 0..nw {
                let children = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(dx, dy)| (2 * y + dy) * prev_w + 2 * x + dx);
                let chart = owner[children[0]];
                let own = chart != NO_CHART
                    && children.iter().all(|&c| owner[c] == chart)
                    && charts[chart as usize].levels > level;
                let idx = y * nw + x;
                let kept: Vec<usize> = if own {
                    next_owner[idx] = chart;
                    let k: Vec<usize> = children.into_iter().filter(|&c| covered[c]).collect();
                    next_covered[idx] = !k.is_empty();
                    k
                } else {
                    children.to_vec()
                };
                if !kept.is_empty() && (!own || next_covered[idx]) {
                    let inv = 1.0 / (kept.len() as f32);
                    for ch in 0..CHANNELS_PER_TEXEL {
                        let sum: f32 = kept
                            .iter()
                            .map(|&c| values[c * CHANNELS_PER_TEXEL + ch])
                            .sum();
                        next_values[idx * CHANNELS_PER_TEXEL + ch] = sum * inv;
                    }
                }
            }
        }
        dilate_chart_isolated(nw, nh, &next_owner, &mut next_covered, &mut next_values);
        owner = next_owner;
        covered = next_covered;
        values = next_values;
        chain.push(BakedMipLevel {
            width: nw as u32,
            height: nh as u32,
            texels: unpack_sh_vec(&values),
        });
    }

    chain
}

fn dilate_chart_isolated(
    width: usize,
    height: usize,
    owner: &[u32],
    covered: &mut [bool],
    values: &mut [f32],
) {
    loop {
        let mut updates: Vec<(usize, [f32; CHANNELS_PER_TEXEL])> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let idx = y * width + x;
                let chart = owner[idx];
                if chart == NO_CHART || covered[idx] {
                    continue;
                }
                let mut acc = [0.0f32; CHANNELS_PER_TEXEL];
                let mut count = 0u32;
                for dy in -1_isize..=1 {
                    for dx in -1_isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (x as isize + dx, y as isize + dy);
                        if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                            continue;
                        }
                        let nb = (ny as usize) * width + (nx as usize);
                        if owner[nb] == chart && covered[nb] {
                            for (dst, &src) in acc.iter_mut().zip(
                                &values[nb * CHANNELS_PER_TEXEL..(nb + 1) * CHANNELS_PER_TEXEL],
                            ) {
                                *dst += src;
                            }
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    for v in &mut acc {
                        *v /= count as f32;
                    }
                    updates.push((idx, acc));
                }
            }
        }
        if updates.is_empty() {
            break;
        }
        for (idx, val) in updates {
            covered[idx] = true;
            values[idx * CHANNELS_PER_TEXEL..(idx + 1) * CHANNELS_PER_TEXEL].copy_from_slice(&val);
        }
    }
}

fn unpack_sh_vec(values: &[f32]) -> Vec<ShL1> {
    values
        .as_chunks::<CHANNELS_PER_TEXEL>()
        .0
        .iter()
        .map(|chunk| ShL1::from_slice(chunk))
        .collect()
}

fn sh_luma(sh: ShL1) -> f64 {
    0.2126 * f64::from(sh.c[0][0]) + 0.7152 * f64::from(sh.c[0][1]) + 0.0722 * f64::from(sh.c[0][2])
}

fn mix_seed(seed: u64, key: u64) -> u64 {
    let mut z = seed ^ key.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn barycentric_2d_inside(p: DVec2, tri: &[DVec2; 3]) -> Option<(f64, f64)> {
    let v0 = tri[1] - tri[0];
    let v1 = tri[2] - tri[0];
    let v2 = p - tri[0];
    let denom = v0.x * v1.y - v1.x * v0.y;
    if denom.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / denom;
    let b1 = (v2.x * v1.y - v1.x * v2.y) * inv;
    let b2 = (v0.x * v2.y - v2.x * v0.y) * inv;
    if b1 >= -1e-6 && b2 >= -1e-6 && b1 + b2 <= 1.0 + 1e-6 {
        let u = b1.clamp(0.0, 1.0);
        let v = b2.clamp(0.0, 1.0 - u);
        Some((u, v))
    } else {
        None
    }
}

fn closest_barycentric_2d(p: DVec2, tri: &[DVec2; 3]) -> (f64, f64) {
    if let Some(uv) = barycentric_2d_inside(p, tri) {
        return uv;
    }
    // Project `p` onto each triangle edge and pick the nearest clamped point.
    let edges = [
        (tri[0], tri[1], (0.0, 0.0), (1.0, 0.0)),
        (tri[1], tri[2], (1.0, 0.0), (0.0, 1.0)),
        (tri[2], tri[0], (0.0, 1.0), (0.0, 0.0)),
    ];
    let mut best_d2 = f64::INFINITY;
    let mut best_uv = (1.0 / 3.0, 1.0 / 3.0);
    for (a, b, uva, uvb) in edges {
        let ab = b - a;
        let len2 = ab.length_squared();
        let t = if len2 > 1e-12 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = a + ab * t;
        let d2 = (p - q).length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            best_uv = (uva.0 + (uvb.0 - uva.0) * t, uva.1 + (uvb.1 - uva.1) * t);
        }
    }
    best_uv
}

fn texel_overlaps(tx: f64, ty: f64, tri: &[DVec2; 3]) -> bool {
    let corners = [
        DVec2::new(tx, ty),
        DVec2::new(tx + 1.0, ty),
        DVec2::new(tx + 1.0, ty + 1.0),
        DVec2::new(tx, ty + 1.0),
    ];
    for &p in tri {
        if p.x >= tx && p.x <= tx + 1.0 && p.y >= ty && p.y <= ty + 1.0 {
            return true;
        }
    }
    for c in corners {
        if barycentric_2d_inside(c, tri).is_some() {
            return true;
        }
    }
    let rect_edges = [
        (corners[0], corners[1]),
        (corners[1], corners[2]),
        (corners[2], corners[3]),
        (corners[3], corners[0]),
    ];
    let tri_edges = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
    for (a, b) in tri_edges {
        for (c, d) in rect_edges {
            if segments_intersect(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

fn segments_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let cross = |u: DVec2, v: DVec2| u.x * v.y - u.y * v.x;
    let d1 = cross(d - c, a - c);
    let d2 = cross(d - c, b - c);
    let d3 = cross(b - a, c - a);
    let d4 = cross(b - a, d - a);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}
