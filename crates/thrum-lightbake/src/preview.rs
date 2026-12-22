//! Offline CPU preview renderer and WP3.5 coloured-corner gallery harness.
//!
//! Renders the panel-lit coloured corner, sheltered floor, chart join on a continuous surface,
//! grounded prop contact shadow, and both sides of a sealed partition directly from decoded
//! [`LightmapProduct`]s alongside an unbaked direct-snapshot render and a higher-sample
//! diagnostic at matched views, scene time, and exposure.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel coordinates, atlas sizes, and 8-bit sRGB channels fit in u32/u8"
)]

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use image::{Rgb, RgbImage};
use serde::Serialize;
use thrum_asset::ContentHash;
use thrum_asset::layout::{CONTAINER_FORMAT, ContainerHeader, SECTION_ALIGN, Section};
use thrum_asset::lightmap_layout::{
    Atlas, Chart, Instance, LayoutMeta, LightmapLayout, MAGIC as LAYOUT_MAGIC, tag as layout_tag,
};

use crate::BakeError;
use crate::coverage::BakeMode;
use crate::eligibility::{
    LightSourceDecl, ReceiverDecl, SceneBakePolicy, SceneLightingDecl, SourceKind,
};
use crate::geometry::{
    BAKE_SCENE_SCHEMA_VERSION, BakeInstanceSpec, BakeMaterial, BakeMeshSource, BakeMeshSpec,
    BakeSceneSpec, LightmapBakeSettings, Ray, SnapshotGeometry, SnapshotHit, TraceScratch,
};
use crate::job::{BakeConfig, BakeRequest, BakeService, JobState, WorkerMode};
use crate::lightmap::LightmapProduct;
use crate::snapshot::SceneInput;
use crate::transport::{SnapshotLightSources, trace_surface_point};

/// Summary metrics for one fresh bake run in the WP3.5 preview suite.
#[derive(Clone, Debug, Serialize)]
pub struct PreviewBakeRunMetrics {
    /// Label of this run (e.g. `"build_a"`, `"build_b"`, `"high_spp_diagnostic"`).
    pub label: String,
    /// Path samples traced per covered texel.
    pub samples_per_texel: u32,
    /// Maximum diffuse bounce depth.
    pub max_bounces: u32,
    /// Lighting revision hex of the baked snapshot.
    pub lighting_revision: String,
    /// Wall-clock bake duration in milliseconds under observed load.
    pub elapsed_ms: u64,
    /// Peak scratch directory bytes reported by the worker.
    pub peak_scratch_bytes: u64,
    /// Serialized binary lightmap product size in bytes (`THRLMP01`).
    pub product_bytes: u64,
    /// Total covered texels traced.
    pub total_texels_traced: u64,
    /// Total ray queries executed.
    pub total_rays_traced: u64,
}

/// Complete WP3.5 preview generation report written alongside the PNG captures.
#[derive(Clone, Debug, Serialize)]
pub struct Wp3PreviewReport {
    /// Chosen sample count for repeated production builds (Build A and Build B).
    pub chosen_samples_per_texel: u32,
    /// Higher-sample diagnostic sample count.
    pub diagnostic_samples_per_texel: u32,
    /// Unbaked direct-snapshot sample count per pixel.
    pub unbaked_samples_per_pixel: u32,
    /// Exposure multiplier shared by every preview and crop.
    pub exposure: f32,
    /// Observed 1-minute system load average if available on Unix.
    pub observed_load_avg_1m: Option<f64>,
    /// Independent bake run metrics (Build A, Build B, High-Sample Diagnostic).
    pub runs: Vec<PreviewBakeRunMetrics>,
    /// Maximum sRGB channel value (0..=255) observed on the dark side of the sealed partition.
    pub dark_partition_max_rgb: u8,
    /// Mean absolute sRGB channel difference (0..=255) between independent Build A and Build B.
    pub build_a_vs_b_mean_abs_diff: f64,
    /// Maximum absolute sRGB channel difference between Build A and Build B on the player-height view.
    pub build_a_vs_b_max_abs_diff: u8,
    /// Step between the two floor charts along their join, for Build A, Build B and the diagnostic.
    pub join_difference: [FloorDifference; 3],
    /// Build A against Build B over the floor between the baffle and the prop.
    pub sheltered_floor_a_vs_b: FloorDifference,
    /// Build A against the diagnostic over the same floor.
    pub sheltered_floor_a_vs_diagnostic: FloorDifference,
    /// Exact replay command.
    pub replay_command: String,
}

#[derive(Clone, Copy, Debug)]
struct Camera {
    eye: DVec3,
    target: DVec3,
    up: DVec3,
    vfov_deg: f64,
}

impl Camera {
    fn ray(&self, u: f64, v: f64, aspect: f64) -> Ray {
        let forward = (self.target - self.eye).normalize();
        let right = forward.cross(self.up).normalize();
        let cam_up = right.cross(forward);
        let half_h = (self.vfov_deg.to_radians() * 0.5).tan();
        let half_w = half_h * aspect;
        let sx = (2.0 * u - 1.0) * half_w;
        let sy = (1.0 - 2.0 * v) * half_h;
        let dir = (forward + right * sx + cam_up * sy).normalize();
        Ray::new(self.eye, dir, 1e-4, 1e6)
    }
}

/// Fine enough for the darkening where a prop meets the floor, which is about 0.1 m wide here.
const TEXELS_PER_METRE: f32 = 20.0;

/// Where the continuous floor is split into two charts.
const FLOOR_JOIN_X: f64 = 2.5;

/// Quad surface definition used to construct both the snapshot geometry and its `THRLML01` layout.
struct GalleryQuad {
    id: &'static str,
    material_id: &'static str,
    corners: [[f32; 3]; 4],
    normal: [f32; 3],
    emissive_source_id: Option<&'static str>,
    laid_out: bool,
    world_w: f64,
    world_h: f64,
}

fn push_gallery_quad(
    quads: &mut Vec<GalleryQuad>,
    id: &'static str,
    material_id: &'static str,
    mut corners: [[f32; 3]; 4],
    normal: [f32; 3],
    emissive_source_id: Option<&'static str>,
    laid_out: bool,
) {
    let p0 = DVec3::from_array(corners[0].map(f64::from));
    let p1 = DVec3::from_array(corners[1].map(f64::from));
    let p2 = DVec3::from_array(corners[2].map(f64::from));
    let expected_n = DVec3::from_array(normal.map(f64::from));
    if (p1 - p0).cross(p2 - p0).dot(expected_n) < 0.0 {
        corners.swap(1, 3);
    }
    let p0 = DVec3::from_array(corners[0].map(f64::from));
    let p1 = DVec3::from_array(corners[1].map(f64::from));
    let p3 = DVec3::from_array(corners[3].map(f64::from));
    quads.push(GalleryQuad {
        id,
        material_id,
        corners,
        normal,
        emissive_source_id,
        laid_out,
        world_w: (p1 - p0).length(),
        world_h: (p3 - p0).length(),
    });
}

fn gallery_quads() -> Vec<GalleryQuad> {
    let mut quads = Vec::new();
    push_main_gallery_quads(&mut quads);
    push_baffle_and_prop_quads(&mut quads);
    push_dark_chamber_quads(&mut quads);
    quads
}

fn push_main_gallery_quads(quads: &mut Vec<GalleryQuad>) {
    let mut push = |id, mat, corners, normal, em, laid_out| {
        push_gallery_quad(quads, id, mat, corners, normal, em, laid_out);
    };

    // Main gallery room: x in [0.0, 4.6], y in [0.0, 3.2], z in [0.0, 5.0].
    // Continuous floor split into TWO separate charted instances along x = 2.5 (chart join!).
    push(
        "floor_west",
        "stone_floor",
        [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 5.0],
            [2.5, 0.0, 5.0],
            [2.5, 0.0, 0.0],
        ],
        [0.0, 1.0, 0.0],
        None,
        true,
    );
    push(
        "floor_east",
        "stone_floor",
        [
            [2.5, 0.0, 0.0],
            [2.5, 0.0, 5.0],
            [4.6, 0.0, 5.0],
            [4.6, 0.0, 0.0],
        ],
        [0.0, 1.0, 0.0],
        None,
        true,
    );
    // Ceiling y = 3.2 (facing -Y)
    push(
        "ceiling",
        "plaster_neutral",
        [
            [0.0, 3.2, 0.0],
            [4.6, 3.2, 0.0],
            [4.6, 3.2, 5.0],
            [0.0, 3.2, 5.0],
        ],
        [0.0, -1.0, 0.0],
        None,
        true,
    );
    // Coloured terracotta accent wall (lit side of sealed partition at x = 4.6, facing -X)
    push(
        "terracotta_wall",
        "terracotta_plaster",
        [
            [4.6, 0.0, 0.0],
            [4.6, 0.0, 5.0],
            [4.6, 3.2, 5.0],
            [4.6, 3.2, 0.0],
        ],
        [-1.0, 0.0, 0.0],
        None,
        true,
    );
    // Back wall z = 0.0 (facing +Z)
    push(
        "wall_north",
        "plaster_neutral",
        [
            [0.0, 0.0, 0.0],
            [4.6, 0.0, 0.0],
            [4.6, 3.2, 0.0],
            [0.0, 3.2, 0.0],
        ],
        [0.0, 0.0, 1.0],
        None,
        true,
    );
    // Front wall z = 5.0 (facing -Z)
    push(
        "wall_south",
        "plaster_neutral",
        [
            [4.6, 0.0, 5.0],
            [0.0, 0.0, 5.0],
            [0.0, 3.2, 5.0],
            [4.6, 3.2, 5.0],
        ],
        [0.0, 0.0, -1.0],
        None,
        true,
    );
    // West wall x = 0.0 (facing +X)
    push(
        "wall_west",
        "plaster_neutral",
        [
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 0.0],
            [0.0, 3.2, 0.0],
            [0.0, 3.2, 5.0],
        ],
        [1.0, 0.0, 0.0],
        None,
        true,
    );

    // Glowing architectural panel on the west wall (x = 0.04, y in [0.95, 2.50], z in [1.15, 2.95]).
    push(
        "glowing_panel",
        "panel_emissive",
        [
            [0.04, 0.95, 2.95],
            [0.04, 0.95, 1.15],
            [0.04, 2.50, 1.15],
            [0.04, 2.50, 2.95],
        ],
        [1.0, 0.0, 0.0],
        Some("glowing_panel"),
        false,
    );
    // Dark surround frame behind the glowing panel
    push(
        "panel_frame",
        "dark_trim",
        [
            [0.02, 0.87, 3.03],
            [0.02, 0.87, 1.07],
            [0.02, 2.58, 1.07],
            [0.02, 2.58, 3.03],
        ],
        [1.0, 0.0, 0.0],
        None,
        true,
    );
}

fn push_baffle_and_prop_quads(quads: &mut Vec<GalleryQuad>) {
    let mut push = |id, mat, corners, normal, em, laid_out| {
        push_gallery_quad(quads, id, mat, corners, normal, em, laid_out);
    };

    // Low architectural baffle/bench sheltering the corner floor from direct panel glare while
    // leaving the upper terracotta wall brightly lit (x in [1.35, 1.55], y in [0, 1.18], z in [0, 2.35]).
    push(
        "baffle_east",
        "dark_oak",
        [
            [1.55, 0.0, 0.0],
            [1.55, 0.0, 2.35],
            [1.55, 1.18, 2.35],
            [1.55, 1.18, 0.0],
        ],
        [1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "baffle_west",
        "dark_oak",
        [
            [1.35, 0.0, 2.35],
            [1.35, 0.0, 0.0],
            [1.35, 1.18, 0.0],
            [1.35, 1.18, 2.35],
        ],
        [-1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "baffle_top",
        "dark_oak",
        [
            [1.35, 1.18, 0.0],
            [1.35, 1.18, 2.35],
            [1.55, 1.18, 2.35],
            [1.55, 1.18, 0.0],
        ],
        [0.0, 1.0, 0.0],
        None,
        true,
    );
    push(
        "baffle_south",
        "dark_oak",
        [
            [1.35, 0.0, 2.35],
            [1.55, 0.0, 2.35],
            [1.55, 1.18, 2.35],
            [1.35, 1.18, 2.35],
        ],
        [0.0, 0.0, 1.0],
        None,
        true,
    );

    // Grounded architectural prop (limestone plinth) sitting flush on floor_east at
    // x in [2.95, 3.60], z in [1.35, 2.00], y in [0.0, 0.68].
    push(
        "prop_west",
        "limestone_prop",
        [
            [2.95, 0.0, 2.00],
            [2.95, 0.0, 1.35],
            [2.95, 0.68, 1.35],
            [2.95, 0.68, 2.00],
        ],
        [-1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "prop_east",
        "limestone_prop",
        [
            [3.60, 0.0, 1.35],
            [3.60, 0.0, 2.00],
            [3.60, 0.68, 2.00],
            [3.60, 0.68, 1.35],
        ],
        [1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "prop_north",
        "limestone_prop",
        [
            [2.95, 0.0, 1.35],
            [3.60, 0.0, 1.35],
            [3.60, 0.68, 1.35],
            [2.95, 0.68, 1.35],
        ],
        [0.0, 0.0, -1.0],
        None,
        true,
    );
    push(
        "prop_south",
        "limestone_prop",
        [
            [3.60, 0.0, 2.00],
            [2.95, 0.0, 2.00],
            [2.95, 0.68, 2.00],
            [3.60, 0.68, 2.00],
        ],
        [0.0, 0.0, 1.0],
        None,
        true,
    );
    push(
        "prop_top",
        "limestone_prop",
        [
            [2.95, 0.68, 1.35],
            [2.95, 0.68, 2.00],
            [3.60, 0.68, 2.00],
            [3.60, 0.68, 1.35],
        ],
        [0.0, 1.0, 0.0],
        None,
        true,
    );
}

fn push_dark_chamber_quads(quads: &mut Vec<GalleryQuad>) {
    let mut push = |id, mat, corners, normal, em, laid_out| {
        push_gallery_quad(quads, id, mat, corners, normal, em, laid_out);
    };

    // Sealed dark chamber beyond the partition (x in [4.78, 7.20], y in [0.0, 3.2], z in [0.0, 5.0]).
    // Partition thickness is 0.18m (x = 4.60 .. 4.78) with full floor/ceiling/wall seals.
    push(
        "dark_partition_face",
        "plaster_neutral",
        [
            [4.78, 0.0, 5.0],
            [4.78, 0.0, 0.0],
            [4.78, 3.2, 0.0],
            [4.78, 3.2, 5.0],
        ],
        [1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "dark_floor",
        "stone_floor",
        [
            [4.78, 0.0, 0.0],
            [4.78, 0.0, 5.0],
            [7.20, 0.0, 5.0],
            [7.20, 0.0, 0.0],
        ],
        [0.0, 1.0, 0.0],
        None,
        true,
    );
    push(
        "dark_ceiling",
        "plaster_neutral",
        [
            [4.78, 3.2, 0.0],
            [7.20, 3.2, 0.0],
            [7.20, 3.2, 5.0],
            [4.78, 3.2, 5.0],
        ],
        [0.0, -1.0, 0.0],
        None,
        true,
    );
    push(
        "dark_wall_east",
        "plaster_neutral",
        [
            [7.20, 0.0, 0.0],
            [7.20, 0.0, 5.0],
            [7.20, 3.2, 5.0],
            [7.20, 3.2, 0.0],
        ],
        [-1.0, 0.0, 0.0],
        None,
        true,
    );
    push(
        "dark_wall_north",
        "plaster_neutral",
        [
            [4.78, 0.0, 0.0],
            [7.20, 0.0, 0.0],
            [7.20, 3.2, 0.0],
            [4.78, 3.2, 0.0],
        ],
        [0.0, 0.0, 1.0],
        None,
        true,
    );
    push(
        "dark_wall_south",
        "plaster_neutral",
        [
            [7.20, 0.0, 5.0],
            [4.78, 0.0, 5.0],
            [4.78, 3.2, 5.0],
            [7.20, 3.2, 5.0],
        ],
        [0.0, 0.0, -1.0],
        None,
        true,
    );
}

/// Pack all laid-out quads into a validated `THRLML01` lightmap layout binary with padded,
/// mip-aligned per-instance charts.
fn build_gallery_layout(quads: &[GalleryQuad], texels_per_unit: f32) -> Result<Vec<u8>, BakeError> {
    let atlas_size: u32 = 512;
    let max_levels: u32 = 3;
    let padding: u32 = 2;
    let align: u32 = 1 << (max_levels - 1); // 4 texels

    let mut laid_out: Vec<&GalleryQuad> = quads.iter().filter(|q| q.laid_out).collect();
    laid_out.sort_by(|a, b| a.id.cmp(b.id));

    let mut charts = Vec::with_capacity(laid_out.len());
    let mut instances = Vec::with_capacity(laid_out.len());
    let mut corners: Vec<[f32; 2]> = Vec::with_capacity(laid_out.len() * 6);
    let mut tri_charts: Vec<u32> = Vec::with_capacity(laid_out.len() * 2);
    let mut names = String::new();

    let mut cursor_x: u32 = 0;
    let mut cursor_y: u32 = 0;
    let mut row_h: u32 = 0;

    for (idx, q) in laid_out.iter().enumerate() {
        // Size and centre the chart as `thrum_cook::lightmap` does, so surface edges fall between
        // texel centres here just as they do in the layout a game uses.
        let extent = [q.world_w, q.world_h].map(|metres| metres * f64::from(texels_per_unit));
        let [iw, ih] = extent.map(|texels| ((texels - 1e-3).ceil() as u32).max(2));
        let aw = (iw + padding * 2).div_ceil(align) * align;
        let ah = (ih + padding * 2).div_ceil(align) * align;
        if cursor_x + aw > atlas_size {
            cursor_x = 0;
            cursor_y += row_h;
            row_h = 0;
        }
        if cursor_y + ah > atlas_size {
            return Err(BakeError::InvalidInput(
                "gallery layout exceeded atlas size",
            ));
        }
        let alloc = [cursor_x, cursor_y, aw, ah];
        let interior = [cursor_x + padding, cursor_y + padding, iw, ih];
        cursor_x += aw;
        row_h = row_h.max(ah);

        let chart_idx = idx as u32;
        charts.push(Chart {
            atlas: 0,
            levels: max_levels,
            allocation: alloc,
            interior,
        });

        let edge = |start: u32, size: u32, extent: f64| {
            let lo = f64::from(start) + (f64::from(size) - extent) * 0.5;
            [lo, lo + extent].map(|texel| texel / f64::from(atlas_size))
        };
        let [u0, u1] = edge(interior[0], iw, extent[0]);
        let [v0, v1] = edge(interior[1], ih, extent[1]);
        let c0 = [u0 as f32, v0 as f32];
        let c1 = [u1 as f32, v0 as f32];
        let c2 = [u1 as f32, v1 as f32];
        let c3 = [u0 as f32, v1 as f32];

        let corner_start = corners.len() as u32;
        corners.extend_from_slice(&[c0, c1, c2, c0, c2, c3]);
        tri_charts.extend_from_slice(&[chart_idx, chart_idx]);

        names.push_str(q.id);
        instances.push(Instance {
            mesh: *ContentHash::of(q.id.as_bytes()).as_bytes(),
            transform: DMat4::IDENTITY.to_cols_array(),
            id_end: names.len() as u32,
            chart_start: chart_idx,
            chart_end: chart_idx + 1,
            corner_start,
            corner_end: corners.len() as u32,
            reserved: 0,
        });
    }

    let meta = LayoutMeta {
        texels_per_unit,
        atlas_limit: atlas_size,
        max_levels,
        padding,
    };
    let atlases = [Atlas {
        width: atlas_size,
        height: atlas_size,
        levels: max_levels,
        reserved: 0,
    }];

    let bytes = encode_thrum_container(
        LAYOUT_MAGIC,
        &[
            (
                layout_tag::META,
                size_of::<LayoutMeta>() as u32,
                1,
                bytemuck::bytes_of(&meta),
            ),
            (
                layout_tag::ATLASES,
                size_of::<Atlas>() as u32,
                1,
                bytemuck::cast_slice(&atlases),
            ),
            (
                layout_tag::CHARTS,
                size_of::<Chart>() as u32,
                charts.len() as u64,
                bytemuck::cast_slice(&charts),
            ),
            (
                layout_tag::INSTANCES,
                size_of::<Instance>() as u32,
                instances.len() as u64,
                bytemuck::cast_slice(&instances),
            ),
            (
                layout_tag::CORNERS,
                size_of::<[f32; 2]>() as u32,
                corners.len() as u64,
                bytemuck::cast_slice(&corners),
            ),
            (
                layout_tag::TRIANGLE_CHARTS,
                size_of::<u32>() as u32,
                tri_charts.len() as u64,
                bytemuck::cast_slice(&tri_charts),
            ),
            (layout_tag::NAMES, 1, names.len() as u64, names.as_bytes()),
        ],
    );
    // Validate with `thrum-asset`'s official parser before returning.
    LightmapLayout::open(&bytes)
        .map_err(|_| BakeError::InvalidInput("generated gallery layout failed validation"))?;
    Ok(bytes)
}

fn encode_thrum_container(magic: [u8; 8], sections: &[([u8; 4], u32, u64, &[u8])]) -> Vec<u8> {
    let header_len = size_of::<ContainerHeader>();
    let table_len = sections.len() * size_of::<Section>();
    let mut offset = align_up(header_len + table_len, SECTION_ALIGN);
    let mut records = Vec::with_capacity(sections.len());
    for &(tag, elem_size, count, payload) in sections {
        records.push(Section {
            tag,
            element_size: elem_size,
            offset: offset as u64,
            count,
            reserved: 0,
        });
        offset = align_up(offset + payload.len(), SECTION_ALIGN);
    }
    let total_len = offset;
    let header = ContainerHeader {
        magic,
        format: CONTAINER_FORMAT,
        section_count: sections.len() as u32,
        total_len: total_len as u64,
        reserved: [0; 5],
    };
    let mut out = vec![0u8; total_len];
    out[..header_len].copy_from_slice(bytemuck::bytes_of(&header));
    let table_bytes = bytemuck::cast_slice(&records);
    out[header_len..header_len + table_bytes.len()].copy_from_slice(table_bytes);
    for (rec, &(_, _, _, payload)) in records.iter().zip(sections.iter()) {
        let start = rec.offset as usize;
        out[start..start + payload.len()].copy_from_slice(payload);
    }
    out
}

const fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}

fn build_gallery_scene_spec(
    quads: &[GalleryQuad],
    samples_per_texel: u32,
    max_bounces: u32,
    seed: u64,
) -> BakeSceneSpec {
    let mut decl = SceneLightingDecl::new("wp3_gallery", ContentHash::of(b"wp3-gallery"));
    decl.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    decl.sources = vec![LightSourceDecl::static_source(
        "glowing_panel",
        SourceKind::EmissiveSurface,
    )];
    decl.receivers = quads
        .iter()
        .filter(|q| q.laid_out)
        .map(|q| ReceiverDecl::static_receiver(q.id))
        .collect();

    let meshes = quads
        .iter()
        .map(|q| BakeMeshSpec {
            id: q.id.to_owned(),
            source: BakeMeshSource::Inline {
                positions: q.corners.to_vec(),
                normals: vec![q.normal; 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
        })
        .collect();

    let instances = quads
        .iter()
        .map(|q| BakeInstanceSpec {
            id: q.id.to_owned(),
            mesh_id: q.id.to_owned(),
            material_id: q.material_id.to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: q.emissive_source_id.map(str::to_owned),
            casts_shadow: true,
        })
        .collect();

    BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_gallery".to_owned(),
        materials: vec![
            BakeMaterial::diffuse("stone_floor", [0.68, 0.66, 0.63]),
            BakeMaterial::diffuse("plaster_neutral", [0.74, 0.72, 0.69]),
            BakeMaterial::diffuse("terracotta_plaster", [0.82, 0.14, 0.09]),
            BakeMaterial::diffuse("dark_oak", [0.22, 0.18, 0.15]),
            BakeMaterial::diffuse("limestone_prop", [0.64, 0.62, 0.59]),
            BakeMaterial::diffuse("dark_trim", [0.08, 0.08, 0.09]),
            BakeMaterial::emissive("panel_emissive", [0.0; 3], [14.0, 12.2, 9.8]),
        ],
        meshes,
        instances,
        lamps: Vec::new(),
        lighting_decl: decl,
        lightmap_layout_blob: Some("layout/gallery.lightmap_layout".to_owned()),
        bake_settings: LightmapBakeSettings {
            samples_per_texel,
            max_bounces,
            denoise: true,
            seed,
        },
    }
}

/// Procedural architectural normal detail (stone tiles on floors, subtle vertical plaster fluting
/// on walls) so directional SH normal-map response is clearly legible across views.
fn evaluate_shading_normal(material_id: &str, world_pos: DVec3, geo_normal: DVec3) -> DVec3 {
    let n = geo_normal.normalize_or(DVec3::Y);
    if material_id == "stone_floor" {
        // Large 0.5m stone floor tiles with crisp bevelled joints + gentle stone surface undulation.
        // The joints sit at 0.25, 0.75, ... so the chart join at x = 2.5 crosses the middle of a
        // tile, where no groove can disguise it.
        let tile = 0.50;
        let fx = (world_pos.x / tile + 0.5).rem_euclid(1.0);
        let fz = (world_pos.z / tile + 0.5).rem_euclid(1.0);
        let bevel = 0.045;
        let mut gx = 0.0;
        let mut gz = 0.0;
        if fx < bevel {
            gx = -0.32 * (1.0 - fx / bevel);
        } else if fx > 1.0 - bevel {
            gx = 0.32 * (1.0 - (1.0 - fx) / bevel);
        }
        if fz < bevel {
            gz = -0.32 * (1.0 - fz / bevel);
        } else if fz > 1.0 - bevel {
            gz = 0.32 * (1.0 - (1.0 - fz) / bevel);
        }
        let micro_x = 0.05 * (world_pos.x * 19.0 + world_pos.z * 7.0).sin();
        let micro_z = 0.05 * (world_pos.z * 17.0 - world_pos.x * 11.0).cos();
        return DVec3::new(gx + micro_x, 1.0, gz + micro_z).normalize();
    }
    if material_id == "terracotta_plaster" || material_id == "plaster_neutral" {
        // Subtle vertical architectural rib/plaster relief along the wall tangent.
        let up = if n.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
        let tangent = up.cross(n).normalize();
        let bitangent = n.cross(tangent);
        let u = world_pos.dot(tangent);
        let v = world_pos.dot(bitangent);
        let flute = 0.24 * (u * 2.0 * PI / 0.16).cos();
        let plaster = 0.06 * (u * 13.0 + v * 9.0).sin();
        let band = 0.10 * (v * 2.0 * PI / 0.45).sin();
        return (n + tangent * (flute + plaster) + bitangent * band).normalize();
    }
    if material_id == "limestone_prop" {
        let up = if n.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
        let tangent = up.cross(n).normalize();
        let u = world_pos.dot(tangent);
        // Even tooling lines. An irregular pattern here would look like noise in the bake.
        let tooling = 0.12 * (u * 2.0 * PI / 0.05).sin();
        return (n + tangent * tooling).normalize();
    }
    n
}

fn aces_tonemap(linear: [f32; 3], exposure: f32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for ch in 0..3 {
        let x = (linear[ch] * exposure).max(0.0);
        let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
        let srgb = if mapped <= 0.003_130_8 {
            mapped * 12.92
        } else {
            1.055 * mapped.clamp(0.0, 1.0).powf(1.0 / 2.4) - 0.055
        };
        out[ch] = (srgb.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    out
}

/// Primary rays for each pixel, along each axis. Both renderers use the same grid.
const PRIMARY_RAYS_PER_AXIS: u32 = 3;
const RENDER_THREADS: u32 = 6;

/// Render `width * height` pixels, averaging the linear colour `shade` returns for each primary ray
/// that hits a non-emissive surface. `shade` receives the hit, the shading normal and a ray seed.
fn render(
    geom: &SnapshotGeometry,
    camera: Camera,
    [width, height]: [u32; 2],
    exposure: f32,
    shade: impl Fn(&SnapshotHit, DVec3, u64, &mut TraceScratch) -> [f32; 3] + Sync,
) -> RgbImage {
    let aspect = f64::from(width) / f64::from(height);
    let grid = f64::from(PRIMARY_RAYS_PER_AXIS);
    let ray_count = PRIMARY_RAYS_PER_AXIS * PRIMARY_RAYS_PER_AXIS;
    let pixel = |px: u32, py: u32, scratch: &mut TraceScratch| {
        let mut sum = [0.0f32; 3];
        for ray_idx in 0..ray_count {
            let sx = (f64::from(ray_idx % PRIMARY_RAYS_PER_AXIS) + 0.5) / grid;
            let sy = (f64::from(ray_idx / PRIMARY_RAYS_PER_AXIS) + 0.5) / grid;
            let ray = camera.ray(
                (f64::from(px) + sx) / f64::from(width),
                (f64::from(py) + sy) / f64::from(height),
                aspect,
            );
            let Some(hit) = geom.closest_hit(ray, scratch) else {
                continue;
            };
            let mat = &geom.materials()[hit.material_index];
            let linear = if mat.emissive.iter().any(|&e| e > 0.0) {
                mat.emissive
            } else {
                let normal = evaluate_shading_normal(
                    &hit.material_id,
                    hit.world_position,
                    hit.facing_geometric_normal(),
                );
                let seed = u64::from(py * width + px) * u64::from(ray_count) + u64::from(ray_idx);
                let irradiance = shade(&hit, normal, seed, scratch);
                std::array::from_fn(|ch| {
                    irradiance[ch] * mat.diffuse_albedo[ch] / std::f32::consts::PI
                })
            };
            for (dst, value) in sum.iter_mut().zip(linear) {
                *dst += value / ray_count as f32;
            }
        }
        Rgb(aces_tonemap(sum, exposure))
    };

    let mut img = RgbImage::new(width, height);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..RENDER_THREADS)
            .map(|worker| {
                let pixel = &pixel;
                scope.spawn(move || {
                    let mut scratch = TraceScratch::new();
                    (worker..height)
                        .step_by(RENDER_THREADS as usize)
                        .map(|py| {
                            let row: Vec<_> =
                                (0..width).map(|px| pixel(px, py, &mut scratch)).collect();
                            (py, row)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in workers {
            for (py, row) in worker.join().expect("preview render thread panicked") {
                for (px, colour) in (0..).zip(row) {
                    img.put_pixel(px, py, colour);
                }
            }
        }
    });
    img
}

fn render_from_lightmap(
    geom: &SnapshotGeometry,
    layout: &LightmapLayout<'_>,
    product: &LightmapProduct,
    camera: Camera,
    size: [u32; 2],
    exposure: f32,
) -> RgbImage {
    render(geom, camera, size, exposure, |hit, normal, _, _| {
        product
            .sample_hit_irradiance(
                layout,
                &hit.instance_id,
                hit.triangle_index as usize,
                hit.barycentric,
                0,
                normal,
            )
            .unwrap_or([0.0; 3])
    })
}

fn render_direct_unbaked(
    geom: &SnapshotGeometry,
    sources: &SnapshotLightSources,
    camera: Camera,
    size: [u32; 2],
    samples_per_pixel: u32,
    max_bounces: u32,
    exposure: f32,
) -> RgbImage {
    let samples = samples_per_pixel.div_ceil(PRIMARY_RAYS_PER_AXIS * PRIMARY_RAYS_PER_AXIS);
    render(
        geom,
        camera,
        size,
        exposure,
        |hit, normal, seed, scratch| {
            trace_surface_point(
                geom,
                sources,
                None,
                &hit.instance_id,
                hit.world_position,
                hit.facing_geometric_normal(),
                samples,
                max_bounces,
                seed ^ 0x51A7_1234,
                scratch,
            )
            .total_sh
            .evaluate_irradiance(normal)
        },
    )
}

/// How far two readings of the same floor differ, as a fraction of their mean brightness.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct FloorDifference {
    /// Mean absolute difference.
    pub mean: f64,
    /// 95th percentile of the absolute difference.
    pub p95: f64,
    /// Largest absolute difference.
    pub max: f64,
    /// Mean signed difference, which exposes a bias that noise would average away.
    pub signed_mean: f64,
}

fn floor_difference(pairs: impl Iterator<Item = (f64, f64)>) -> FloorDifference {
    let signed: Vec<f64> = pairs.map(|(a, b)| 2.0 * (b - a) / (a + b)).collect();
    let mut sizes: Vec<f64> = signed.iter().map(|d| d.abs()).collect();
    sizes.sort_by(f64::total_cmp);
    let count = sizes.len() as f64;
    FloorDifference {
        mean: sizes.iter().sum::<f64>() / count,
        p95: sizes[sizes.len() * 95 / 100],
        max: sizes[sizes.len() - 1],
        signed_mean: signed.iter().sum::<f64>() / count,
    }
}

/// Brightness an upward normal receives at `(x, z)` on the floor chart west or east of `x = 2.5`.
fn floor_luma(
    layout: &LightmapLayout<'_>,
    product: &LightmapProduct,
    east: bool,
    x: f64,
    z: f64,
) -> f64 {
    let (id, x0, x1) = if east {
        ("floor_east", FLOOR_JOIN_X, 4.6)
    } else {
        ("floor_west", 0.0, FLOOR_JOIN_X)
    };
    // Corners run (x0, 0), (x0, 5), (x1, 5), (x1, 0), split into triangles 0-1-2 and 0-2-3.
    let (along, across) = (z / 5.0, (x - x0) / (x1 - x0));
    let (triangle, barycentric) = if along >= across {
        (0, [along - across, across])
    } else {
        (1, [along, across - along])
    };
    let [r, g, b] = product
        .sample_hit_irradiance(layout, id, triangle, barycentric, 0, DVec3::Y)
        .unwrap_or([0.0; 3])
        .map(f64::from);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Compare both floor charts at the same points along their join.
fn join_difference(layout: &LightmapLayout<'_>, product: &LightmapProduct) -> FloorDifference {
    floor_difference((1..100).map(|i| {
        let z = f64::from(i) * 0.05;
        (
            floor_luma(layout, product, false, FLOOR_JOIN_X, z),
            floor_luma(layout, product, true, FLOOR_JOIN_X, z),
        )
    }))
}

/// Compare two products over the floor between the baffle and the prop.
fn sheltered_floor_difference(
    layout: &LightmapLayout<'_>,
    a: &LightmapProduct,
    b: &LightmapProduct,
) -> FloorDifference {
    floor_difference((0..44).flat_map(|zi| {
        (0..27).map(move |xi| {
            let (x, z) = (1.6 + f64::from(xi) * 0.05, 0.1 + f64::from(zi) * 0.05);
            let east = x > FLOOR_JOIN_X;
            (
                floor_luma(layout, a, east, x, z),
                floor_luma(layout, b, east, x, z),
            )
        })
    }))
}

fn run_fresh_bake(
    worker_exe: &Path,
    store_root: &Path,
    layout_file: &Path,
    spec: &BakeSceneSpec,
    label: &str,
) -> Result<(LightmapProduct, PreviewBakeRunMetrics), BakeError> {
    if store_root.exists() {
        fs::remove_dir_all(store_root).map_err(|s| BakeError::io(store_root, s))?;
    }
    let service = BakeService::new(BakeConfig {
        store_root: store_root.to_path_buf(),
        worker_binary: worker_exe.to_path_buf(),
        default_scratch_allowance_bytes: 32 * 1024 * 1024,
        default_chunk_bytes: 4096,
    })?;
    let input = SceneInput::new(&spec.scene_id, "wp3-lightmap-v2")
        .with_metadata(spec.to_metadata_bytes()?)
        .with_source_file("layout/gallery.lightmap_layout", layout_file);

    let start = Instant::now();
    let job_ref = service.request(BakeRequest {
        input,
        scratch_allowance_bytes: Some(32 * 1024 * 1024),
        worker_mode: WorkerMode::BakeLightmap {
            chunk_texels: 256,
            chunk_delay_ms: 0,
        },
    })?;

    let deadline = Instant::now() + Duration::from_mins(20);
    let final_status = loop {
        let status = service.status(&job_ref)?;
        if status.state != JobState::Running && status.state != JobState::Pending {
            break status;
        }
        if Instant::now() >= deadline {
            return Err(BakeError::InvalidInput("WP3 preview bake timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let elapsed_ms = start.elapsed().as_millis() as u64;
    if final_status.state != JobState::Completed {
        return Err(BakeError::InvalidInput("WP3 preview bake failed"));
    }

    let rev = job_ref.revision_hash()?;
    let product = service
        .load_lightmap_product(rev)?
        .ok_or(BakeError::ProductNotFound(rev))?;
    let lm_path = store_root
        .join("products")
        .join("by-revision")
        .join(format!("{}.lightmap", rev.to_hex()));
    let product_bytes = fs::metadata(&lm_path)
        .map_err(|s| BakeError::io(&lm_path, s))?
        .len();

    let metrics = PreviewBakeRunMetrics {
        label: label.to_owned(),
        samples_per_texel: spec.bake_settings.samples_per_texel,
        max_bounces: spec.bake_settings.max_bounces,
        lighting_revision: rev.to_hex(),
        elapsed_ms,
        peak_scratch_bytes: final_status.scratch_bytes_peak,
        product_bytes,
        total_texels_traced: product.meta.total_texels_traced,
        total_rays_traced: product.meta.total_rays_traced,
    };
    Ok((product, metrics))
}

fn crop_native(src: &RgbImage, x0: u32, y0: u32, w: u32, h: u32) -> RgbImage {
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let sx = (x0 + x).min(src.width() - 1);
            let sy = (y0 + y).min(src.height() - 1);
            out.put_pixel(x, y, *src.get_pixel(sx, sy));
        }
    }
    out
}

fn stitch_horizontal(images: &[&RgbImage], gap: u32) -> RgbImage {
    let h = images.iter().map(|i| i.height()).max().unwrap_or(1);
    let w: u32 =
        images.iter().map(|i| i.width()).sum::<u32>() + gap * images.len().saturating_sub(1) as u32;
    let mut out = RgbImage::from_pixel(w, h, Rgb([28, 28, 32]));
    let mut x_off = 0;
    for img in images {
        for y in 0..img.height() {
            for x in 0..img.width() {
                out.put_pixel(x_off + x, y, *img.get_pixel(x, y));
            }
        }
        x_off += img.width() + gap;
    }
    out
}

fn stitch_2x2(tl: &RgbImage, tr: &RgbImage, bl: &RgbImage, br: &RgbImage, gap: u32) -> RgbImage {
    let top = stitch_horizontal(&[tl, tr], gap);
    let bot = stitch_horizontal(&[bl, br], gap);
    let w = top.width().max(bot.width());
    let h = top.height() + bot.height() + gap;
    let mut out = RgbImage::from_pixel(w, h, Rgb([28, 28, 32]));
    for y in 0..top.height() {
        for x in 0..top.width() {
            out.put_pixel(x, y, *top.get_pixel(x, y));
        }
    }
    for y in 0..bot.height() {
        for x in 0..bot.width() {
            out.put_pixel(x, top.height() + gap + y, *bot.get_pixel(x, y));
        }
    }
    out
}

fn save_png(path: &Path, img: &RgbImage) -> Result<(), BakeError> {
    img.save(path)
        .map_err(|_| BakeError::InvalidInput("failed to write preview PNG"))
}

fn observed_load_avg_1m() -> Option<f64> {
    #[cfg(unix)]
    {
        let out = std::process::Command::new("uptime").output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let marker = text.find("load average")?;
        let after = &text[marker..];
        let colon = after.find(':')?;
        let first = after[colon + 1..].split_whitespace().next()?;
        first.trim_end_matches(',').parse::<f64>().ok()
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Run the full WP3.5 offline CPU preview suite, writing all PNG previews, native-size crops,
/// side-by-side comparisons, and `metrics.json` into `out_dir`.
///
/// # Errors
/// Returns an error if baking, layout validation, or writing PNG/JSON files fails.
///
/// # Panics
/// Panics if a bake or render thread panics.
pub fn run_wp3_preview_suite(
    worker_exe: &Path,
    out_dir: &Path,
    chosen_spp: u32,
    diagnostic_spp: u32,
    unbaked_spp: u32,
) -> Result<Wp3PreviewReport, BakeError> {
    fs::create_dir_all(out_dir).map_err(|s| BakeError::io(out_dir, s))?;
    let work_dir = out_dir.join("_work");
    fs::create_dir_all(&work_dir).map_err(|s| BakeError::io(&work_dir, s))?;

    let quads = gallery_quads();
    let layout_bytes = build_gallery_layout(&quads, TEXELS_PER_METRE)?;
    let layout_file = work_dir.join("gallery.lightmap_layout");
    fs::write(&layout_file, &layout_bytes).map_err(|s| BakeError::io(&layout_file, s))?;
    let layout = LightmapLayout::open(&layout_bytes)
        .map_err(|_| BakeError::InvalidInput("open gallery layout"))?;

    let spec_a = build_gallery_scene_spec(&quads, chosen_spp, 3, 101);
    let spec_b = build_gallery_scene_spec(&quads, chosen_spp, 3, 202);
    let spec_diag = build_gallery_scene_spec(&quads, diagnostic_spp, 3, 303);

    // The three bakes run side by side in stores of their own, so their times include each other's
    // load.
    let bake = |label: &'static str, spec: &BakeSceneSpec| {
        run_fresh_bake(
            worker_exe,
            &work_dir.join(format!("store_{label}")),
            &layout_file,
            spec,
            label,
        )
    };
    let load_at_start = observed_load_avg_1m();
    let (built_a, built_b, built_diag) = std::thread::scope(|scope| {
        let a = scope.spawn(|| bake("build_a", &spec_a));
        let b = scope.spawn(|| bake("build_b", &spec_b));
        let diag = bake("high_spp_diagnostic", &spec_diag);
        (
            a.join().expect("build A thread panicked"),
            b.join().expect("build B thread panicked"),
            diag,
        )
    });
    let ((prod_a, metrics_a), (prod_b, metrics_b), (prod_diag, metrics_diag)) =
        (built_a?, built_b?, built_diag?);

    let geom = SnapshotGeometry::build(&spec_a, &BTreeMap::new())?;
    let sources = SnapshotLightSources::build(&spec_a, &geom);

    let exposure = 0.72_f32;
    let (w, h) = (960u32, 540u32);

    // 1. Player-height main view looking across the gallery toward the panel, terracotta corner,
    //    floor chart join (x = 2.5), and grounded prop with contact shadow.
    let cam_player = Camera {
        eye: DVec3::new(1.55, 1.58, 4.65),
        target: DVec3::new(2.85, 1.02, 1.45),
        up: DVec3::Y,
        vfov_deg: 56.0,
    };

    let img_player_a = render_from_lightmap(&geom, &layout, &prod_a, cam_player, [w, h], exposure);
    let img_player_b = render_from_lightmap(&geom, &layout, &prod_b, cam_player, [w, h], exposure);
    let img_player_diag =
        render_from_lightmap(&geom, &layout, &prod_diag, cam_player, [w, h], exposure);
    let img_player_unbaked = render_direct_unbaked(
        &geom,
        &sources,
        cam_player,
        [w, h],
        unbaked_spp,
        3,
        exposure,
    );

    save_png(&out_dir.join("player_height_build_a.png"), &img_player_a)?;
    save_png(&out_dir.join("player_height_build_b.png"), &img_player_b)?;
    save_png(
        &out_dir.join("player_height_unbaked.png"),
        &img_player_unbaked,
    )?;
    save_png(
        &out_dir.join("player_height_high_spp.png"),
        &img_player_diag,
    )?;
    let compare_player = stitch_2x2(
        &img_player_a,
        &img_player_b,
        &img_player_unbaked,
        &img_player_diag,
        6,
    );
    save_png(&out_dir.join("compare_player_height.png"), &compare_player)?;

    // Measure Build A vs Build B pixel stability on the player-height view.
    let mut sum_diff = 0u64;
    let mut max_diff = 0u8;
    for (pa, pb) in img_player_a.pixels().zip(img_player_b.pixels()) {
        for ch in 0..3 {
            let d = pa.0[ch].abs_diff(pb.0[ch]);
            sum_diff += u64::from(d);
            max_diff = max_diff.max(d);
        }
    }
    let mean_diff = sum_diff as f64 / (f64::from(w) * f64::from(h) * 3.0);

    // 2. Short 5-frame sequence at player height panning past the corner.
    render_sequence_strip(&geom, &layout, &prod_a, &prod_b, out_dir, exposure)?;

    // 3. Native-size close-up crops (chart join, prop foot, both sides of sealed partition).
    let dark_max = render_native_crops(
        &geom,
        &sources,
        &layout,
        &prod_a,
        &prod_b,
        out_dir,
        unbaked_spp,
        exposure,
    )?;

    // Clean up temporary bake stores inside `_work` so evidence stays crisp.
    drop(fs::remove_dir_all(&work_dir));

    let report = Wp3PreviewReport {
        chosen_samples_per_texel: chosen_spp,
        diagnostic_samples_per_texel: diagnostic_spp,
        unbaked_samples_per_pixel: unbaked_spp,
        exposure,
        observed_load_avg_1m: load_at_start,
        join_difference: [&prod_a, &prod_b, &prod_diag].map(|p| join_difference(&layout, p)),
        sheltered_floor_a_vs_b: sheltered_floor_difference(&layout, &prod_a, &prod_b),
        sheltered_floor_a_vs_diagnostic: sheltered_floor_difference(&layout, &prod_a, &prod_diag),
        runs: vec![metrics_a, metrics_b, metrics_diag],
        dark_partition_max_rgb: dark_max,
        build_a_vs_b_mean_abs_diff: mean_diff,
        build_a_vs_b_max_abs_diff: max_diff,
        replay_command: format!(
            "cargo run --release --locked --offline -p thrum-lightbake --bin thrum-lightbake-worker -- render-wp3-preview --out {} --spp {chosen_spp} --diag-spp {diagnostic_spp} --unbaked-spp {unbaked_spp}",
            PathBuf::from(".orchestrate/evidence/LIGHT-BAKING/WP3/preview").display()
        ),
    };
    let report_path = out_dir.join("metrics.json");
    let json = serde_json::to_vec_pretty(&report)?;
    fs::write(&report_path, json).map_err(|s| BakeError::io(&report_path, s))?;
    Ok(report)
}

fn render_sequence_strip(
    geom: &SnapshotGeometry,
    layout: &LightmapLayout<'_>,
    prod_a: &LightmapProduct,
    prod_b: &LightmapProduct,
    out_dir: &Path,
    exposure: f32,
) -> Result<(), BakeError> {
    let seq_cams = [
        Camera {
            eye: DVec3::new(1.55, 1.58, 4.65),
            target: DVec3::new(1.40, 1.30, 1.85),
            up: DVec3::Y,
            vfov_deg: 56.0,
        },
        Camera {
            eye: DVec3::new(1.75, 1.58, 4.35),
            target: DVec3::new(2.35, 1.15, 1.65),
            up: DVec3::Y,
            vfov_deg: 56.0,
        },
        Camera {
            eye: DVec3::new(2.00, 1.58, 4.00),
            target: DVec3::new(3.15, 1.00, 1.55),
            up: DVec3::Y,
            vfov_deg: 56.0,
        },
        Camera {
            eye: DVec3::new(2.25, 1.58, 3.60),
            target: DVec3::new(3.75, 0.92, 1.45),
            up: DVec3::Y,
            vfov_deg: 56.0,
        },
        Camera {
            eye: DVec3::new(2.40, 1.58, 3.15),
            target: DVec3::new(4.15, 0.85, 1.15),
            up: DVec3::Y,
            vfov_deg: 56.0,
        },
    ];
    let (sw, sh) = (640u32, 360u32);
    let mut seq_a_imgs = Vec::with_capacity(seq_cams.len());
    let mut seq_b_imgs = Vec::with_capacity(seq_cams.len());
    for (idx, &cam) in seq_cams.iter().enumerate() {
        let fa = render_from_lightmap(geom, layout, prod_a, cam, [sw, sh], exposure);
        let fb = render_from_lightmap(geom, layout, prod_b, cam, [sw, sh], exposure);
        save_png(
            &out_dir.join(format!("seq_{:02}_build_a.png", idx + 1)),
            &fa,
        )?;
        save_png(
            &out_dir.join(format!("seq_{:02}_build_b.png", idx + 1)),
            &fb,
        )?;
        seq_a_imgs.push(fa);
        seq_b_imgs.push(fb);
    }
    let refs_a: Vec<&RgbImage> = seq_a_imgs.iter().collect();
    let refs_b: Vec<&RgbImage> = seq_b_imgs.iter().collect();
    save_png(
        &out_dir.join("seq_strip_build_a.png"),
        &stitch_horizontal(&refs_a, 4),
    )?;
    save_png(
        &out_dir.join("seq_strip_build_b.png"),
        &stitch_horizontal(&refs_b, 4),
    )
}

fn render_native_crops(
    geom: &SnapshotGeometry,
    sources: &SnapshotLightSources,
    layout: &LightmapLayout<'_>,
    prod_a: &LightmapProduct,
    prod_b: &LightmapProduct,
    out_dir: &Path,
    unbaked_spp: u32,
    exposure: f32,
) -> Result<u8, BakeError> {
    let cam_join = Camera {
        eye: DVec3::new(2.50, 1.35, 3.85),
        target: DVec3::new(2.50, 0.0, 2.25),
        up: DVec3::Y,
        vfov_deg: 44.0,
    };
    let join_a = render_from_lightmap(geom, layout, prod_a, cam_join, [320, 240], exposure);
    let join_b = render_from_lightmap(geom, layout, prod_b, cam_join, [320, 240], exposure);
    let join_u = render_direct_unbaked(
        geom,
        sources,
        cam_join,
        [320, 240],
        unbaked_spp,
        3,
        exposure,
    );
    let crop_join_a = crop_native(&join_a, 60, 40, 200, 160);
    let crop_join_b = crop_native(&join_b, 60, 40, 200, 160);
    let crop_join_u = crop_native(&join_u, 60, 40, 200, 160);
    save_png(&out_dir.join("crop_chart_join_build_a.png"), &crop_join_a)?;
    save_png(
        &out_dir.join("crop_chart_join_compare.png"),
        &stitch_horizontal(&[&crop_join_a, &crop_join_b, &crop_join_u], 6),
    )?;

    let cam_prop = Camera {
        eye: DVec3::new(2.15, 0.85, 3.15),
        target: DVec3::new(3.25, 0.18, 1.65),
        up: DVec3::Y,
        vfov_deg: 42.0,
    };
    let prop_a = render_from_lightmap(geom, layout, prod_a, cam_prop, [320, 240], exposure);
    let prop_b = render_from_lightmap(geom, layout, prod_b, cam_prop, [320, 240], exposure);
    let prop_u = render_direct_unbaked(
        geom,
        sources,
        cam_prop,
        [320, 240],
        unbaked_spp,
        3,
        exposure,
    );
    let crop_prop_a = crop_native(&prop_a, 40, 40, 240, 180);
    let crop_prop_b = crop_native(&prop_b, 40, 40, 240, 180);
    let crop_prop_u = crop_native(&prop_u, 40, 40, 240, 180);
    save_png(&out_dir.join("crop_prop_foot_build_a.png"), &crop_prop_a)?;
    save_png(
        &out_dir.join("crop_prop_foot_compare.png"),
        &stitch_horizontal(&[&crop_prop_a, &crop_prop_b, &crop_prop_u], 6),
    )?;

    let cam_part_lit = Camera {
        eye: DVec3::new(3.20, 0.85, 3.60),
        target: DVec3::new(4.60, 0.45, 2.20),
        up: DVec3::Y,
        vfov_deg: 48.0,
    };
    let cam_part_dark = Camera {
        eye: DVec3::new(6.18, 0.85, 3.60),
        target: DVec3::new(4.78, 0.45, 2.20),
        up: DVec3::Y,
        vfov_deg: 48.0,
    };
    let part_lit = render_from_lightmap(geom, layout, prod_a, cam_part_lit, [280, 200], exposure);
    let part_dark = render_from_lightmap(geom, layout, prod_a, cam_part_dark, [280, 200], exposure);
    let dark_max = part_dark.pixels().flat_map(|p| p.0).max().unwrap_or(0);
    save_png(&out_dir.join("partition_lit_build_a.png"), &part_lit)?;
    save_png(&out_dir.join("partition_dark_build_a.png"), &part_dark)?;
    save_png(
        &out_dir.join("crop_partition_both_sides.png"),
        &stitch_horizontal(&[&part_lit, &part_dark], 6),
    )?;
    Ok(dark_max)
}
