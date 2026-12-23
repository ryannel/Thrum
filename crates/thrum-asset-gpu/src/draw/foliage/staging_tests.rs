//! Device-free tests for VEGETATION WP5: prepared placements, spatial candidate discovery,
//! sparse history, dirty-checked instance buffer writes and exhaustive-selection parity.

use std::sync::Arc;

use glam::{Mat4, Vec3};
use thrum_render::contribution::{ShadowBounds, SunCasterVolume};

use crate::FoliageStagingStats;
use crate::foliage::{
    Cover, CrownView, CrownViewTable, DetailThresholds, FOLIAGE_REFERENCE_HEIGHT_PX,
    FoliageDetailBand, FoliageInstance, PlantTier, RadialView, TierIndex, TierSource, WHITE,
    foliage_cull_volume, plant_phase, select_octahedral_triangle, wind_displacement_bound,
};

use super::impostor::{ImpostorInstanceGpu, impostor_rest_box, impostor_role};
use super::select::test_select::PlantHistory;
use super::select::{StageView, TierFrame};
use super::spatial::PreparedPlant;
use super::stage_state::{GeometryStageState, ImpostorStageState};
use super::{Caster, Instance};

pub(super) const EXTENT: [f32; 2] = [1280.0, 720.0];
const REF_H: f32 = FOLIAGE_REFERENCE_HEIGHT_PX;

pub(super) fn camera_vp(eye: Vec3, yaw: f32, pitch: f32) -> [[f32; 4]; 4] {
    let forward = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    let view = glam::camera::rh::view::look_at_mat4(eye, eye + forward, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective_infinite(
        58.0_f32.to_radians(),
        EXTENT[0] / EXTENT[1],
        0.05,
    );
    (proj * view).to_cols_array_2d()
}

fn finite_camera_vp(eye: Vec3, yaw: f32, pitch: f32) -> [[f32; 4]; 4] {
    let forward = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    let view = glam::camera::rh::view::look_at_mat4(eye, eye + forward, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(
        58.0_f32.to_radians(),
        EXTENT[0] / EXTENT[1],
        0.05,
        250.0,
    );
    (proj * view).to_cols_array_2d()
}

/// Minimal valid 18-view octahedral crown table for device-free impostor staging tests.
pub(super) fn test_crown_table() -> Arc<CrownViewTable> {
    let mut dirs = Vec::with_capacity(18);
    // 6 cardinal + 12 edge directions on the unit sphere (upper + equator + lower)
    let raw: [[f32; 3]; 18] = [
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 1.0],
        [-1.0, 1.0, 0.0],
        [0.0, 1.0, -1.0],
        [1.0, 0.0, 1.0],
        [-1.0, 0.0, 1.0],
        [-1.0, 0.0, -1.0],
        [1.0, 0.0, -1.0],
        [1.0, -1.0, 0.0],
        [0.0, -1.0, 1.0],
        [-1.0, -1.0, 0.0],
        [0.0, -1.0, -1.0],
    ];
    for (i, d) in (0_u32..).zip(raw) {
        let dir = Vec3::from_array(d).normalize();
        let up_ref = if dir.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y };
        let right = up_ref.cross(dir).normalize();
        let up = dir.cross(right).normalize();
        let gx = i % 6;
        let gy = i / 6;
        dirs.push(CrownView {
            direction: dir.to_array(),
            right: right.to_array(),
            up: up.to_array(),
            extent_m: [4.5, 5.0],
            depth_m: [-4.5, 4.5],
            tile: [gx * 64, gy * 64, 64, 64],
        });
    }
    let tris = vec![
        [0, 6, 7],
        [0, 7, 8],
        [0, 8, 9],
        [0, 9, 6],
        [6, 1, 10],
        [6, 10, 7],
        [7, 10, 2],
        [7, 2, 11],
        [7, 11, 8],
        [8, 11, 3],
        [8, 3, 12],
        [8, 12, 9],
        [9, 12, 4],
        [9, 4, 13],
        [9, 13, 6],
        [6, 13, 1],
        [5, 14, 15],
        [5, 15, 16],
        [5, 16, 17],
        [5, 17, 14],
        [14, 1, 10],
        [14, 10, 15],
        [15, 10, 2],
        [15, 2, 11],
        [15, 11, 16],
        [16, 11, 3],
        [16, 3, 12],
        [16, 12, 17],
        [17, 12, 4],
        [17, 4, 13],
        [17, 13, 14],
        [14, 13, 1],
    ];
    Arc::new(
        CrownViewTable::new([0.0, 4.5, 0.0], [512, 256], dirs, tris).expect("valid crown table"),
    )
}

pub(super) fn plant_box(plant: &FoliageInstance) -> ShadowBounds {
    let model = Mat4::from_cols_array_2d(&plant.placement().transform);
    crate::draw::world_caster_bounds(model, Vec3::new(-1.6, 0.0, -1.6), Vec3::new(1.6, 9.0, 1.6))
        .expect("finite box")
}

/// Independent reference that derives every plant's placement directly from `(root, scale, yaw)`
/// on every frame, matching the pre-WP5 staging behaviour.
struct ReferenceOracle {
    plants: Vec<FoliageInstance>,
    geom_boxes: Vec<Option<ShadowBounds>>,
    imp_boxes: Vec<ShadowBounds>,
    table: Arc<CrownViewTable>,
    geom_tiers: Vec<PlantTier>,
    imp_tiers: Vec<PlantTier>,
    index: TierIndex,
    geom_main_ret: PlantHistory,
    geom_main_pend: PlantHistory,
    geom_sec_ret: Vec<bool>,
    geom_sec_pend: Vec<bool>,
    imp_main_ret: PlantHistory,
    imp_main_pend: PlantHistory,
    imp_sec_ret: Vec<bool>,
    imp_sec_pend: Vec<bool>,
    geom_cell: Option<ShadowBounds>,
    imp_cell: Option<ShadowBounds>,
    /// The packed colour each planting ID must carry.
    colour: fn(u64) -> u32,
}

/// A distinct colour for every ID of the nine-step stand.
fn id_colour(id: u64) -> u32 {
    u32::try_from(id * 0x0001_2345 % 0x00FF_FFFF).expect("24 bits")
}

impl ReferenceOracle {
    fn new(
        plants: Vec<FoliageInstance>,
        table: Arc<CrownViewTable>,
        index: TierIndex,
        geom_tiers: Vec<PlantTier>,
        imp_tiers: Vec<PlantTier>,
    ) -> Self {
        let half = table.max_half_extent_m();
        let geom_boxes: Vec<Option<ShadowBounds>> =
            plants.iter().map(|p| Some(plant_box(p))).collect();
        let imp_boxes: Vec<ShadowBounds> = plants
            .iter()
            .map(|p| impostor_rest_box(p, table.pivot_m, half).expect("box"))
            .collect();
        let geom_cell = geom_boxes
            .iter()
            .flatten()
            .copied()
            .reduce(ShadowBounds::union);
        let imp_cell = imp_boxes.iter().copied().reduce(ShadowBounds::union);
        let n = plants.len();
        Self {
            plants,
            geom_boxes,
            imp_boxes,
            table,
            geom_tiers,
            imp_tiers,
            index,
            geom_main_ret: PlantHistory::new(n),
            geom_main_pend: PlantHistory::new(n),
            geom_sec_ret: vec![false; n],
            geom_sec_pend: vec![false; n],
            imp_main_ret: PlantHistory::new(n),
            imp_main_pend: PlantHistory::new(n),
            imp_sec_ret: vec![false; n],
            imp_sec_pend: vec![false; n],
            geom_cell,
            imp_cell,
            colour: |_| WHITE,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to [0, 1] before rounding to unorm16"
    )]
    fn geom_instance(
        &self,
        plant: &FoliageInstance,
        corresponds: bool,
        cover: Cover,
        previous_sink: f32,
    ) -> Instance {
        let u = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Instance {
            model: plant.placement().transform,
            phase: plant_phase(plant.id),
            colour_history: (self.colour)(plant.id) | u32::from(corresponds) << 24,
            cover: [u(cover.lo), u(cover.hi), u(cover.sink), u(previous_sink)],
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to [0, 1] before rounding to unorm16"
    )]
    fn imp_instance(
        &self,
        plant: &FoliageInstance,
        toward: [f32; 3],
        history_valid: bool,
        cover: Cover,
    ) -> ImpostorInstanceGpu {
        let (tri, weights) = select_octahedral_triangle(&self.table, toward, plant.yaw_degrees);
        let model = Mat4::from_cols_array_2d(&plant.placement().transform);
        let u = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u32;
        let packed = u(cover.lo) | (u(cover.hi) << 16);
        ImpostorInstanceGpu {
            model0: model.x_axis.to_array(),
            model1: model.y_axis.to_array(),
            model2: model.z_axis.to_array(),
            model3: model.w_axis.to_array(),
            phase_flags: [
                plant_phase(plant.id),
                f32::from(u8::from(history_valid)),
                0.5,
                plant.scale,
            ],
            view_indices: [tri[0], tri[1], tri[2], packed],
            view_weights: [
                weights[0],
                weights[1],
                weights[2],
                (self.colour)(plant.id) as f32,
            ],
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::type_complexity,
        reason = "reference oracle mirrors staging inputs and returns all staged lists"
    )]
    fn stage_main(
        &mut self,
        eye: Vec3,
        vp: [[f32; 4]; 4],
        wind: [f32; 2],
        toward_sun: [f32; 3],
        has_history: bool,
        bypass: bool,
        coarse_for_geometry: bool,
    ) -> (
        Vec<Instance>,
        u32,
        Vec<Caster>,
        Vec<ImpostorInstanceGpu>,
        Vec<ImpostorInstanceGpu>,
        Vec<Option<ShadowBounds>>,
    ) {
        let pad = wind_displacement_bound(wind);
        let cull = foliage_cull_volume(vp, EXTENT);
        let radial = RadialView::new(vp, REF_H, eye.to_array());
        let mut proj = Vec::new();
        self.index.project(radial, &mut proj);

        // Geometry main
        let geom_cell_vis = bypass
            || self
                .geom_cell
                .and_then(|b| b.expanded([pad, 0.0, pad]))
                .is_none_or(|b| b.overlaps_clip(cull));
        self.geom_main_pend.clear();
        let mut g_vis = Vec::new();
        let mut g_vis_c = Vec::new();
        let mut g_sun = Vec::new();
        let mut g_sun_c = Vec::new();
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = self
                .index
                .cover(&proj, self.geom_tiers[i], self.geom_main_ret.admitted[i]);
            if !cover.admitted {
                continue;
            }
            self.geom_main_pend.admitted[i] = true;
            self.geom_main_pend.sink[i] = cover.sink;
            let p_box = self.geom_boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]));
            let in_view = geom_cell_vis && (bypass || p_box.is_none_or(|b| b.overlaps_clip(cull)));
            let corr = in_view && self.geom_main_ret.drawn[i] && has_history;
            let prev_sink = if corr {
                self.geom_main_ret.sink[i]
            } else {
                cover.sink
            };
            let inst = self.geom_instance(plant, corr, cover, prev_sink);
            let caster = Caster::new(p_box, self.index.crown_m(self.geom_tiers[i]));
            if in_view {
                self.geom_main_pend.draw(i, cover);
                g_vis.push(inst);
                g_vis_c.push(caster);
            } else {
                g_sun.push(inst);
                g_sun_c.push(caster);
            }
        }
        let g_vis_count = u32::try_from(g_vis.len()).expect("visible count");
        g_vis.extend(g_sun);
        g_vis_c.extend(g_sun_c);

        // Impostor main + shadow
        let imp_cell_vis = bypass
            || self
                .imp_cell
                .and_then(|b| b.expanded([pad, 0.0, pad]))
                .is_none_or(|b| b.overlaps_clip(cull));
        self.imp_main_pend.clear();
        let mut i_main = Vec::new();
        let mut i_shadow = Vec::new();
        let mut i_boxes = Vec::new();
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = self
                .index
                .cover(&proj, self.imp_tiers[i], self.imp_main_ret.admitted[i]);
            let sized = proj
                .get(self.imp_tiers[i].slot as usize)
                .is_some_and(|px| !px.is_nan());
            let Some(role) = impostor_role(sized.then_some(cover), true, coarse_for_geometry)
            else {
                continue;
            };
            self.imp_main_pend.admitted[i] = role.admitted;
            let p_box = self.imp_boxes[i]
                .expanded([pad, 0.0, pad])
                .unwrap_or(self.imp_boxes[i]);
            if role.casts {
                i_boxes.push(Some(p_box));
                i_shadow.push(self.imp_instance(plant, toward_sun, false, cover));
            }
            let in_view = imp_cell_vis && (bypass || p_box.overlaps_clip(cull));
            if !(role.admitted && in_view) {
                continue;
            }
            self.imp_main_pend.draw(i, cover);
            let pivot = Vec3::new(
                plant.root[0],
                plant.root[1] + self.table.pivot_m[1] * plant.scale,
                plant.root[2],
            );
            let to_eye = (eye - pivot).normalize_or_zero();
            i_main.push(self.imp_instance(
                plant,
                to_eye.to_array(),
                self.imp_main_ret.drawn[i] && has_history,
                cover,
            ));
        }
        (g_vis, g_vis_count, g_vis_c, i_main, i_shadow, i_boxes)
    }

    fn stage_secondary(
        &mut self,
        eye: Vec3,
        vp: [[f32; 4]; 4],
        wind: [f32; 2],
        bypass: bool,
    ) -> (Vec<Instance>, Vec<ImpostorInstanceGpu>) {
        let pad = wind_displacement_bound(wind);
        let cull = foliage_cull_volume(vp, EXTENT);
        let radial = RadialView::new(vp, REF_H, eye.to_array());
        let mut proj = Vec::new();
        self.index.project(radial, &mut proj);

        let geom_cell_vis = bypass
            || self
                .geom_cell
                .and_then(|b| b.expanded([pad, 0.0, pad]))
                .is_none_or(|b| b.overlaps_clip(cull));
        self.geom_sec_pend.fill(false);
        let mut g_sec = Vec::new();
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = self
                .index
                .cover(&proj, self.geom_tiers[i], self.geom_sec_ret[i]);
            if !cover.admitted {
                continue;
            }
            self.geom_sec_pend[i] = true;
            let p_box = self.geom_boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]));
            if geom_cell_vis && (bypass || p_box.is_none_or(|b| b.overlaps_clip(cull))) {
                g_sec.push(self.geom_instance(plant, false, cover, cover.sink));
            }
        }

        let imp_cell_vis = bypass
            || self
                .imp_cell
                .and_then(|b| b.expanded([pad, 0.0, pad]))
                .is_none_or(|b| b.overlaps_clip(cull));
        self.imp_sec_pend.fill(false);
        let mut i_sec = Vec::new();
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = self
                .index
                .cover(&proj, self.imp_tiers[i], self.imp_sec_ret[i]);
            if !cover.admitted {
                continue;
            }
            self.imp_sec_pend[i] = true;
            let p_box = self.imp_boxes[i]
                .expanded([pad, 0.0, pad])
                .unwrap_or(self.imp_boxes[i]);
            if imp_cell_vis && (bypass || p_box.overlaps_clip(cull)) {
                let pivot = Vec3::new(
                    plant.root[0],
                    plant.root[1] + self.table.pivot_m[1] * plant.scale,
                    plant.root[2],
                );
                let to_eye = (eye - pivot).normalize_or_zero();
                i_sec.push(self.imp_instance(plant, to_eye.to_array(), false, cover));
            }
        }
        (g_sec, i_sec)
    }

    fn submitted(&mut self) {
        self.geom_main_ret.commit(&self.geom_main_pend);
        self.geom_sec_ret.copy_from_slice(&self.geom_sec_pend);
        self.imp_main_ret.commit(&self.imp_main_pend);
        self.imp_sec_ret.copy_from_slice(&self.imp_sec_pend);
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::items_after_statements,
    reason = "single end-to-end 9-step staging sequence test"
)]
fn foliage_staging_nine_step_sequence_matches_reference_with_zero_derived_placements() {
    let table = test_crown_table();
    let thresholds = DetailThresholds {
        full_px: 220.0,
        transition_high_px: 180.0,
        transition_low_px: 130.0,
        hysteresis_px: 6.0,
    };
    let geom_band = FoliageDetailBand {
        min_proj_px: thresholds.transition_low_px,
        max_proj_px: f32::INFINITY,
        hysteresis_px: thresholds.hysteresis_px,
        crown_height_m: table.crown_height_m(),
        crown_pivot_y_m: table.pivot_m[1],
    };

    // 48 plants spanning near (full geometry), crossover (both), far (impostor) and off-screen.
    let mut plants = Vec::new();
    for iz in 0_u64..8 {
        for ix in 0_u64..6 {
            let id = 1000 + (iz * 6 + ix);
            let x = -28.0 + ix as f32 * 11.0;
            let z = -12.0 - iz as f32 * 14.0;
            plants.push(FoliageInstance {
                id,
                root: [x, 0.0, z],
                scale: 0.9 + ((id % 5) as f32) * 0.06,
                yaw_degrees: ((id * 47) % 360) as f32,
            });
        }
    }

    let (index, mut batch_tiers) = TierIndex::build([
        (
            plants.as_slice(),
            TierSource::Geometry {
                band: geom_band,
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            plants.as_slice(),
            TierSource::Impostor {
                max_proj_px: thresholds.transition_high_px,
                hysteresis_px: thresholds.hysteresis_px,
                transition_band_px: (thresholds.transition_low_px, thresholds.transition_high_px),
                crown_height_m: table.crown_height_m(),
                crown_pivot_y_m: table.pivot_m[1],
            },
        ),
    ])
    .expect("valid tiers");
    let imp_tiers = batch_tiers.pop().expect("imp");
    let geom_tiers = batch_tiers.pop().expect("geom");

    let geom_prepared: Vec<PreparedPlant> = plants
        .iter()
        .map(|p| PreparedPlant::geometry(p, Some(plant_box(p))).coloured(id_colour(p.id)))
        .collect();
    let half = table.max_half_extent_m();
    let imp_prepared: Vec<PreparedPlant> = plants
        .iter()
        .map(|p| {
            let b = impostor_rest_box(p, table.pivot_m, half).expect("box");
            PreparedPlant::impostor(p, table.pivot_m, b).coloured(id_colour(p.id))
        })
        .collect();

    let mut geom = GeometryStageState::new(geom_prepared, Some(geom_band), true, 1);
    geom.set_tiers(geom_tiers.clone(), &index);
    let mut imp = ImpostorStageState::new(imp_prepared, Arc::clone(&table), true, 1);
    imp.set_tiers(imp_tiers.clone(), &index, vec![true; plants.len()]);

    let mut oracle =
        ReferenceOracle::new(plants.clone(), table, index.clone(), geom_tiers, imp_tiers);
    oracle.colour = id_colour;
    let geom_cell = oracle.geom_cell;
    let imp_cell = oracle.imp_cell;

    struct Step {
        label: &'static str,
        eye: Vec3,
        yaw: f32,
        sec_eye: Option<Vec3>,
        sec_yaw: f32,
        wind: [f32; 2],
        sun: [f32; 3],
        history_reset: bool,
        bypass: bool,
    }

    let base_eye = Vec3::new(0.0, 2.0, 10.0);
    let base_sec = Vec3::new(4.0, -2.0, 12.0);
    let sun_a = Vec3::new(0.6, 0.5, 0.6).normalize().to_array();
    let sun_b = Vec3::new(-0.7, 0.4, 0.5).normalize().to_array();

    let steps = [
        // (1) First frame after bind
        Step {
            label: "1-first",
            eye: base_eye,
            yaw: 0.0,
            sec_eye: Some(base_sec),
            sec_yaw: 0.05,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (2a) Second identical frame (main correspondence flips 0 -> 1)
        Step {
            label: "2a-repeat",
            eye: base_eye,
            yaw: 0.0,
            sec_eye: Some(base_sec),
            sec_yaw: 0.05,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (2b) Third identical frame (history settled: 0 instance writes for both batches in both views!)
        Step {
            label: "2b-settled",
            eye: base_eye,
            yaw: 0.0,
            sec_eye: Some(base_sec),
            sec_yaw: 0.05,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (3a) Camera moved forward: plants enter/leave frustum and cross detail band
        Step {
            label: "3a-forward",
            eye: Vec3::new(6.0, 2.0, -18.0),
            yaw: 0.25,
            sec_eye: Some(Vec3::new(6.0, -2.0, -14.0)),
            sec_yaw: 0.20,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (3b) Camera moved back: cross detail band in opposite direction
        Step {
            label: "3b-back",
            eye: base_eye,
            yaw: 0.0,
            sec_eye: Some(base_sec),
            sec_yaw: 0.05,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // Settle at base_eye before (4)
        Step {
            label: "3c-settle",
            eye: base_eye,
            yaw: 0.0,
            sec_eye: Some(base_sec),
            sec_yaw: 0.05,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (4) Camera rotated slightly in place with admitted plants unchanged -> 0 geometry writes!
        Step {
            label: "4-tiny-turn-unchanged",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [0.0, 0.0],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (5) Wind changed
        Step {
            label: "5-wind-changed",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // Settle before (6)
        Step {
            label: "5b-settle",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_a,
            history_reset: false,
            bypass: false,
        },
        // (6) Sun direction changed with camera held -> ONLY far crown's Sun caster instances written!
        Step {
            label: "6-sun-changed",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_b,
            history_reset: false,
            bypass: false,
        },
        // (7) History reset
        Step {
            label: "7-history-reset",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_b,
            history_reset: true,
            bypass: false,
        },
        // (8) Culling bypassed
        Step {
            label: "8-bypass-culling",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_b,
            history_reset: false,
            bypass: true,
        },
        // (9a) Secondary view absent for one frame
        Step {
            label: "9a-sec-absent",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: None,
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_b,
            history_reset: false,
            bypass: false,
        },
        // (9b) Secondary view back
        Step {
            label: "9b-sec-back",
            eye: base_eye,
            yaw: 0.0005,
            sec_eye: Some(base_sec),
            sec_yaw: 0.0505,
            wind: [9.5, 2.5],
            sun: sun_b,
            history_reset: false,
            bypass: false,
        },
    ];

    let mut had_prior_frame = false;
    for step in &steps {
        let mut stats = FoliageStagingStats::default();
        let has_history = had_prior_frame && !step.history_reset;
        let vp = camera_vp(step.eye, step.yaw, -0.05);
        let cull = foliage_cull_volume(vp, EXTENT);
        let pad = wind_displacement_bound(step.wind);
        let radial = RadialView::new(vp, REF_H, step.eye.to_array());
        let tf = TierFrame::from_view(&index, radial);
        let sv = StageView {
            cull,
            tiers: tf,
            bypass_culling: step.bypass,
            pad,
        };
        let g_cell_vis = sv.sees_cell(geom_cell.and_then(|b| b.expanded([pad, 0.0, pad])));
        let i_cell_vis = step.bypass
            || imp_cell
                .and_then(|b| b.expanded([pad, 0.0, pad]))
                .is_none_or(|b| b.overlaps_clip(cull));

        let g_out = geom.stage_main(sv, g_cell_vis, has_history, None, &mut stats);
        let i_out = imp.stage_main(
            step.eye,
            cull,
            i_cell_vis,
            pad,
            step.bypass,
            has_history,
            true,
            step.sun,
            None,
            tf,
            &mut stats,
        );

        let (g_sec_write, g_sec_count, i_sec_write, i_sec_count) =
            if let Some(sec_eye) = step.sec_eye {
                let svp = camera_vp(sec_eye, step.sec_yaw, -0.05);
                let scull = foliage_cull_volume(svp, EXTENT);
                let srad = RadialView::new(svp, REF_H, sec_eye.to_array());
                let stf = TierFrame::from_view(&index, srad);
                let ssv = StageView {
                    cull: scull,
                    tiers: stf,
                    bypass_culling: step.bypass,
                    pad,
                };
                let gs_vis = ssv.sees_cell(geom_cell.and_then(|b| b.expanded([pad, 0.0, pad])));
                let is_vis = step.bypass
                    || imp_cell
                        .and_then(|b| b.expanded([pad, 0.0, pad]))
                        .is_none_or(|b| b.overlaps_clip(scull));
                let (gw, gc) = geom.stage_secondary_slot(0, ssv, gs_vis, &mut stats);
                let (iw, ic, _) = imp.stage_secondary_slot(
                    0,
                    sec_eye,
                    scull,
                    is_vis,
                    pad,
                    step.bypass,
                    stf,
                    &mut stats,
                );
                (gw, gc, iw, ic)
            } else {
                geom.mark_secondary_absent(0);
                imp.mark_secondary_absent(0);
                (false, 0, false, 0)
            };

        // Independent reference comparison
        let (ref_g, ref_g_vis, ref_g_boxes, ref_i_main, ref_i_shadow, ref_i_boxes) = oracle
            .stage_main(
                step.eye,
                vp,
                step.wind,
                step.sun,
                has_history,
                step.bypass,
                true,
            );
        assert_eq!(
            geom.main_uploaded_slice(),
            ref_g.as_slice(),
            "{}: geometry main instances mismatch",
            step.label
        );
        assert_eq!(
            g_out.visible_count, ref_g_vis,
            "{}: geometry visible count mismatch",
            step.label
        );
        assert_eq!(
            g_out.caster_count as usize,
            ref_g.len(),
            "{}: geometry caster count mismatch",
            step.label
        );
        assert_eq!(
            geom.caster_boxes.len(),
            ref_g_boxes.len(),
            "{}: geometry caster boxes len mismatch",
            step.label
        );
        let probe_clip = |axis: usize, lo: f32, hi: f32| -> [[f32; 4]; 4] {
            let mut m = [[0.0_f32; 4]; 4];
            let s = 2.0 / (hi - lo);
            m[axis][0] = s;
            m[3][0] = -(hi + lo) / (hi - lo);
            m[3][2] = 0.5;
            m[3][3] = 1.0;
            m
        };
        let boxes_match = |a: Option<ShadowBounds>, b: Option<ShadowBounds>| -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => (0..3).all(|axis| {
                    [-120.0_f32, -40.0, -10.0, 0.0, 10.0, 40.0]
                        .into_iter()
                        .all(|c| {
                            let slab = probe_clip(axis, c, c + 15.0);
                            a.overlaps_clip(slab) == b.overlaps_clip(slab)
                        })
                }),
                _ => false,
            }
        };
        for (a, b) in geom.caster_boxes.iter().zip(&ref_g_boxes) {
            assert!(
                boxes_match(a.bounds, b.bounds),
                "{}: geometry caster box mismatch",
                step.label
            );
        }
        assert_eq!(
            imp.main_uploaded_slice(),
            ref_i_main.as_slice(),
            "{}: impostor main instances mismatch",
            step.label
        );
        assert_eq!(
            imp.shadow_uploaded_slice(),
            ref_i_shadow.as_slice(),
            "{}: impostor shadow instances mismatch",
            step.label
        );
        assert_eq!(
            imp.shadow_boxes.len(),
            ref_i_boxes.len(),
            "{}: impostor shadow boxes len mismatch",
            step.label
        );
        for (a, b) in imp.shadow_boxes.iter().zip(&ref_i_boxes) {
            assert!(
                boxes_match(a.caster.bounds, *b),
                "{}: impostor shadow box mismatch",
                step.label
            );
        }

        if let Some(sec_eye) = step.sec_eye {
            let svp = camera_vp(sec_eye, step.sec_yaw, -0.05);
            let (ref_g_sec, ref_i_sec) =
                oracle.stage_secondary(sec_eye, svp, step.wind, step.bypass);
            assert_eq!(
                geom.secondary_uploaded_slice(0),
                ref_g_sec.as_slice(),
                "{}: geometry secondary instances mismatch",
                step.label
            );
            assert_eq!(g_sec_count as usize, ref_g_sec.len());
            assert_eq!(
                imp.secondary_uploaded_slice(0),
                ref_i_sec.as_slice(),
                "{}: impostor secondary instances mismatch",
                step.label
            );
            assert_eq!(i_sec_count as usize, ref_i_sec.len());
        } else {
            assert_eq!(g_sec_count, 0);
            assert_eq!(i_sec_count, 0);
            assert!(!g_sec_write && !i_sec_write);
        }

        // WP5.1 required counter invariants
        assert_eq!(
            stats.placements_derived, 0,
            "{}: derived placement after bind",
            step.label
        );
        match step.label {
            "1-first" => {
                assert!(g_out.write_buffer, "first frame must write geometry main");
                assert!(i_out.write_main, "first frame must write impostor main");
                assert!(i_out.write_shadow, "first frame must write impostor shadow");
                assert!(g_sec_write, "first frame must write geometry secondary");
                assert!(i_sec_write, "first frame must write impostor secondary");
            }
            "2b-settled" => {
                assert!(
                    !g_out.write_buffer,
                    "settled frame must not write geometry main"
                );
                assert!(
                    !i_out.write_main,
                    "settled frame must not write impostor main"
                );
                assert!(
                    !i_out.write_shadow,
                    "settled frame must not write impostor shadow"
                );
                assert!(
                    !g_sec_write,
                    "settled frame must not write geometry secondary"
                );
                assert!(
                    !i_sec_write,
                    "settled frame must not write impostor secondary"
                );
                assert_eq!(stats.plants_tested, 0, "settled frame must visit 0 entries");
                assert_eq!(
                    stats.distinct_entries_visited, 0,
                    "settled frame must visit 0 distinct entries"
                );
                assert_eq!(stats.groups_visited, 0, "settled frame must visit 0 groups");
            }
            "4-tiny-turn-unchanged" => {
                assert!(
                    !g_out.write_buffer && !g_sec_write,
                    "step (4) must write no geometry instance buffers when admitted plants are unchanged"
                );
            }
            "6-sun-changed" => {
                assert!(
                    i_out.write_shadow,
                    "step (6) must write far crown Sun caster instances"
                );
                assert!(
                    !g_out.write_buffer && !g_sec_write && !i_out.write_main && !i_sec_write,
                    "step (6) must write no other instance buffer"
                );
                assert!(
                    stats.distinct_entries_visited > 0 && stats.sun_entry_visits > 0,
                    "step (6) Sun-only impostor re-stage must count distinct and Sun entry visits"
                );
            }
            _ => {}
        }

        geom.submitted(&mut stats);
        imp.submitted(&mut stats);
        oracle.submitted();
        had_prior_frame = true;
    }
}

#[test]
fn foliage_staging_discarded_frame_restores_buffer_on_next_draw() {
    let band = FoliageDetailBand {
        min_proj_px: 80.0,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 4.0,
        crown_height_m: 9.0,
        crown_pivot_y_m: 4.5,
    };
    let plants: Vec<FoliageInstance> = (0..12)
        .map(|i| FoliageInstance {
            id: 5000 + i,
            root: [-15.0 + i as f32 * 3.0, 0.0, -18.0],
            scale: 1.0,
            yaw_degrees: (i * 30) as f32,
        })
        .collect();
    let (index, mut batch_tiers) = TierIndex::build([(
        plants.as_slice(),
        TierSource::Geometry {
            band,
            crossover_px: None,
            dispersion: None,
        },
    )])
    .expect("valid tiers");
    let tiers = batch_tiers.pop().expect("tiers");
    let prepared: Vec<PreparedPlant> = plants
        .iter()
        .map(|p| PreparedPlant::geometry(p, Some(plant_box(p))))
        .collect();
    let mut geom = GeometryStageState::new(prepared, Some(band), false, 1);
    geom.set_tiers(tiers, &index);

    let eye_a = Vec3::new(0.0, 2.0, 4.0);
    let eye_b = Vec3::new(40.0, 2.0, 4.0);
    let stage_pose = |geom: &mut GeometryStageState, eye: Vec3, has_history: bool| {
        let mut stats = FoliageStagingStats::default();
        let vp = camera_vp(eye, 0.0, 0.0);
        let cull = foliage_cull_volume(vp, EXTENT);
        let tf = TierFrame::from_view(&index, RadialView::new(vp, REF_H, eye.to_array()));
        let sv = StageView {
            cull,
            tiers: tf,
            bypass_culling: false,
            pad: 0.0,
        };
        let out = geom.stage_main(sv, true, has_history, None, &mut stats);
        (out, geom.main_uploaded_slice().to_vec())
    };

    // Frame A submitted
    let (out_a1, buf_a1) = stage_pose(&mut geom, eye_a, false);
    assert!(out_a1.write_buffer && !buf_a1.is_empty());
    geom.submitted(&mut FoliageStagingStats::default());
    // Frame A settled
    let (_, buf_a2) = stage_pose(&mut geom, eye_a, true);
    geom.submitted(&mut FoliageStagingStats::default());

    // Frame B staged (overwrites GPU buffer) and DISCARDED (no submitted()!)
    let (out_b, buf_b) = stage_pose(&mut geom, eye_b, true);
    assert_ne!(buf_b, buf_a2);
    let _ = out_b;

    // Frame C repeats Frame A: MUST rewrite buffer because Frame B overwrote it!
    let (out_c, buf_c) = stage_pose(&mut geom, eye_a, true);
    assert!(
        out_c.write_buffer,
        "after discarded frame overwrote buffer, repeating prior frame must rewrite GPU buffer"
    );
    assert_eq!(buf_c, buf_a2);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "full 126k-site / 378k-entry generated forest staging oracle with casting trees, impostors, mirror and exhaustive replay"
)]
fn foliage_staging_forest_remote_cells_add_zero_visits_and_match_exhaustive_oracle() {
    // WP5.3 (DESIGN.md): 126,041+ distinct sites, 355,630+ tier entries split below 65,536 per
    // batch, comparing reduced (local only) vs full (local + remote wholly-rejectable noncasting
    // cover in the same batch and extra remote batches) AND a separate exhaustive oracle (no
    // SpatialIndex or *StageState) across held, travelling, off-trail (actual near detail) and
    // return frames, including a shadow-casting tree batch with a mirror-only neighbour, a crown
    // impostor batch, secondary mirror view, and SunCasterVolume receivers.
    let local_cover: Vec<FoliageInstance> = (0_u64..200)
        .map(|i| {
            let off_trail = i >= 100;
            let k = i % 100;
            let gx = (k % 10) as f32;
            let gz = (k / 10) as f32;
            let x = if off_trail {
                16.0 + gx * 1.8
            } else {
                -8.0 + gx * 1.8
            };
            let z = -14.0 + gz * 1.5;
            FoliageInstance {
                id: 0x0510_0000 + i,
                root: [x, 0.0, z],
                scale: 1.0,
                yaw_degrees: ((i * 37) % 360) as f32,
            }
        })
        .collect();

    // Casting trees: 14 local trees ahead/beside the trail + 2 mirror-only neighbours behind the
    // main camera (+Z) visible in the reflected mirror view.
    let mut local_trees: Vec<FoliageInstance> = (0_u64..14)
        .map(|i| {
            let x = -22.0 + (i % 7) as f32 * 7.5;
            let z = -18.0 - (i / 7) as f32 * 16.0;
            FoliageInstance {
                id: 0x0500_0000 + i,
                root: [x, 0.0, z],
                scale: 1.0,
                yaw_degrees: ((i * 53) % 360) as f32,
            }
        })
        .collect();
    local_trees.push(FoliageInstance {
        id: 0x0500_0100,
        root: [-3.0, 0.0, 26.0],
        scale: 1.0,
        yaw_degrees: 110.0,
    });
    local_trees.push(FoliageInstance {
        id: 0x0500_0101,
        root: [4.5, 0.0, 32.0],
        scale: 1.0,
        yaw_degrees: 245.0,
    });

    let make_remote_chunk = |chunk: usize| -> Vec<FoliageInstance> {
        let base_id = 0x0520_0000 + (chunk * 42_000) as u64;
        let x0 = 500.0 + (chunk as f32) * 180.0;
        (0_u64..42_000)
            .map(|i| FoliageInstance {
                id: base_id + i,
                root: [
                    x0 + (i % 200) as f32 * 0.85,
                    0.0,
                    -900.0 + (i / 200) as f32 * 2.1,
                ],
                scale: 1.0,
                yaw_degrees: ((i * 29) % 360) as f32,
            })
            .collect()
    };

    let cover_bands = [
        FoliageDetailBand {
            min_proj_px: 45.0,
            max_proj_px: f32::INFINITY,
            hysteresis_px: 2.0,
            crown_height_m: 0.65,
            crown_pivot_y_m: 0.30,
        },
        FoliageDetailBand {
            min_proj_px: 18.0,
            max_proj_px: 45.0,
            hysteresis_px: 2.0,
            crown_height_m: 0.65,
            crown_pivot_y_m: 0.30,
        },
        FoliageDetailBand {
            min_proj_px: 8.0,
            max_proj_px: 18.0,
            hysteresis_px: 2.0,
            crown_height_m: 0.65,
            crown_pivot_y_m: 0.30,
        },
    ];
    let tree_band = FoliageDetailBand {
        min_proj_px: 120.0,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 4.0,
        crown_height_m: 10.0,
        crown_pivot_y_m: 4.5,
    };
    let table = test_crown_table();
    let cover_box = |plant: &FoliageInstance| {
        ShadowBounds::new(
            [plant.root[0] - 0.5, plant.root[1], plant.root[2] - 0.5],
            [
                plant.root[0] + 0.5,
                plant.root[1] + 0.7,
                plant.root[2] + 0.5,
            ],
        )
    };
    let tree_box = |plant: &FoliageInstance| Some(plant_box(plant));

    let build_arm = |full: bool| {
        let mut cover_batches: Vec<(Vec<FoliageInstance>, FoliageDetailBand)> = Vec::new();
        let mut chunk0 = local_cover.clone();
        if full {
            chunk0.extend(make_remote_chunk(0));
        }
        for band in cover_bands {
            cover_batches.push((chunk0.clone(), band));
        }
        if full {
            for c in 1..3 {
                let remote = make_remote_chunk(c);
                for band in cover_bands {
                    cover_batches.push((remote.clone(), band));
                }
            }
        }
        let mut tier_inputs: Vec<(&[FoliageInstance], TierSource)> = cover_batches
            .iter()
            .map(|(p, b)| {
                (
                    p.as_slice(),
                    TierSource::Geometry {
                        band: *b,
                        crossover_px: None,
                        dispersion: None,
                    },
                )
            })
            .collect();
        tier_inputs.push((
            local_trees.as_slice(),
            TierSource::Geometry {
                band: tree_band,
                crossover_px: None,
                dispersion: None,
            },
        ));
        tier_inputs.push((
            local_trees.as_slice(),
            TierSource::Impostor {
                crown_height_m: 10.0,
                crown_pivot_y_m: 4.5,
                max_proj_px: 120.0,
                hysteresis_px: 4.0,
                transition_band_px: (110.0, 120.0),
            },
        ));

        let (index, mut all_tiers) = TierIndex::build(tier_inputs).expect("valid forest tiers");
        let imp_tiers = all_tiers.pop().expect("impostor tiers");
        let tree_tiers = all_tiers.pop().expect("tree tiers");
        let cover_states: Vec<GeometryStageState> = cover_batches
            .iter()
            .zip(all_tiers)
            .map(|((p, b), t)| {
                let prepared: Vec<PreparedPlant> = p
                    .iter()
                    .map(|plant| PreparedPlant::geometry(plant, cover_box(plant)))
                    .collect();
                let mut st = GeometryStageState::new(prepared, Some(*b), false, 1);
                st.set_tiers(t, &index);
                st
            })
            .collect();

        let tree_prepared: Vec<PreparedPlant> = local_trees
            .iter()
            .map(|plant| PreparedPlant::geometry(plant, tree_box(plant)))
            .collect();
        let mut tree_state = GeometryStageState::new(tree_prepared, Some(tree_band), true, 1);
        tree_state.set_tiers(tree_tiers, &index);

        let half = table.max_half_extent_m();
        let imp_prepared: Vec<PreparedPlant> = local_trees
            .iter()
            .map(|plant| {
                let rest =
                    impostor_rest_box(plant, table.pivot_m, half).expect("impostor rest box");
                PreparedPlant::impostor(plant, table.pivot_m, rest)
            })
            .collect();
        let mut imp_state = ImpostorStageState::new(imp_prepared, Arc::clone(&table), true, 1);
        imp_state.set_tiers(imp_tiers, &index, vec![true; local_trees.len()]);

        let cover_entries: usize = cover_batches.iter().map(|(p, _)| p.len()).sum();
        let total_entries = cover_entries + local_trees.len() * 2;
        (index, cover_states, tree_state, imp_state, total_entries)
    };

    let (red_idx, mut red_cover, mut red_trees, mut red_imp, red_entries) = build_arm(false);
    let (full_idx, mut full_cover, mut full_trees, mut full_imp, full_entries) = build_arm(true);
    assert!(
        full_entries >= 355_630,
        "full arm entries {full_entries} < 355,630"
    );
    assert!(red_entries < full_entries);

    // Separate exhaustive oracle over all local cover batches + casting trees + crown impostors
    // (re-derives placements from raw FoliageInstance and projects every entry via TierIndex::project,
    // using zero SpatialIndex or *StageState code).
    let mut oracle_cover_ret: Vec<PlantHistory> = cover_bands
        .iter()
        .map(|_| PlantHistory::new(local_cover.len()))
        .collect();
    let mut oracle_cover_pend: Vec<PlantHistory> = cover_bands
        .iter()
        .map(|_| PlantHistory::new(local_cover.len()))
        .collect();
    let mut oracle_cover_sec: Vec<Vec<bool>> = cover_bands
        .iter()
        .map(|_| vec![false; local_cover.len()])
        .collect();
    let mut oracle_tree_ret = PlantHistory::new(local_trees.len());
    let mut oracle_tree_pend = PlantHistory::new(local_trees.len());
    let mut oracle_tree_sec = vec![false; local_trees.len()];
    let mut oracle_imp_ret = PlantHistory::new(local_trees.len());
    let mut oracle_imp_pend = PlantHistory::new(local_trees.len());
    let mut oracle_imp_sec = vec![false; local_trees.len()];
    let (oracle_idx, mut oracle_tiers) = TierIndex::build([
        (
            local_cover.as_slice(),
            TierSource::Geometry {
                band: cover_bands[0],
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            local_cover.as_slice(),
            TierSource::Geometry {
                band: cover_bands[1],
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            local_cover.as_slice(),
            TierSource::Geometry {
                band: cover_bands[2],
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            local_trees.as_slice(),
            TierSource::Geometry {
                band: tree_band,
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            local_trees.as_slice(),
            TierSource::Impostor {
                crown_height_m: 10.0,
                crown_pivot_y_m: 4.5,
                max_proj_px: 120.0,
                hysteresis_px: 4.0,
                transition_band_px: (110.0, 120.0),
            },
        ),
    ])
    .expect("valid oracle tiers");
    let oracle_imp_tiers = oracle_tiers.pop().expect("oracle imp tiers");
    let oracle_tree_tiers = oracle_tiers.pop().expect("oracle tree tiers");
    let oracle_cover_tiers = oracle_tiers;
    let half = table.max_half_extent_m();

    let sun_dir = Vec3::new(-0.55, 0.50, -0.66).normalize();
    let poses = [
        ("held-1", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
        ("held-2", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
        ("held-settled", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
        ("travelling", Vec3::new(2.0, 2.0, -2.0), -0.15_f32),
        ("off-trail", Vec3::new(13.5, 2.0, -6.0), 1.35_f32),
        ("return-1", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
        ("return-2", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
        ("return-settled", Vec3::new(0.0, 2.0, 6.0), 0.0_f32),
    ];

    for (step_idx, &(label, eye, yaw)) in poses.iter().enumerate() {
        let vp = camera_vp(eye, yaw, -0.15);
        let cull = foliage_cull_volume(vp, EXTENT);
        // Mirror view positioned looking back toward +Z so the mirror-only trees enter it.
        let sec_eye = Vec3::new(eye.x, -eye.y, eye.z);
        let sec_vp = camera_vp(sec_eye, yaw + std::f32::consts::PI, 0.10);
        let sec_cull = foliage_cull_volume(sec_vp, EXTENT);
        let receivers =
            SunCasterVolume::from_projection(finite_camera_vp(eye, yaw, -0.15), sun_dir.to_array());
        let has_history = step_idx > 0;

        // 1) Exhaustive reference replay (zero SpatialIndex / *StageState)
        let mut ref_proj = Vec::new();
        oracle_idx.project(RadialView::new(vp, REF_H, eye.to_array()), &mut ref_proj);
        let mut ref_sproj = Vec::new();
        oracle_idx.project(
            RadialView::new(sec_vp, REF_H, sec_eye.to_array()),
            &mut ref_sproj,
        );

        let mut ref_cover_main = Vec::new();
        let mut ref_cover_sec = Vec::new();
        for b_idx in 0..cover_bands.len() {
            oracle_cover_pend[b_idx].clear();
            let mut sec_pending = vec![false; local_cover.len()];
            for (i, plant) in local_cover.iter().enumerate() {
                let tier = oracle_cover_tiers[b_idx][i];
                let cover = oracle_idx.cover(&ref_proj, tier, oracle_cover_ret[b_idx].admitted[i]);
                if cover.admitted {
                    oracle_cover_pend[b_idx].admitted[i] = true;
                    oracle_cover_pend[b_idx].sink[i] = cover.sink;
                    let pbox = cover_box(plant);
                    if pbox.is_none_or(|b| b.overlaps_clip(cull)) {
                        let corr = oracle_cover_ret[b_idx].drawn[i] && has_history;
                        let ps = if corr {
                            oracle_cover_ret[b_idx].sink[i]
                        } else {
                            cover.sink
                        };
                        oracle_cover_pend[b_idx].draw(i, cover);
                        ref_cover_main.push(Instance::new(plant, corr, cover, ps));
                    }
                }
                let scover = oracle_idx.cover(&ref_sproj, tier, oracle_cover_sec[b_idx][i]);
                if scover.admitted {
                    sec_pending[i] = true;
                    let pbox = cover_box(plant);
                    if pbox.is_none_or(|b| b.overlaps_clip(sec_cull)) {
                        ref_cover_sec.push(Instance::new(plant, false, scover, scover.sink));
                    }
                }
            }
            oracle_cover_ret[b_idx].commit(&oracle_cover_pend[b_idx]);
            oracle_cover_sec[b_idx] = sec_pending;
        }

        oracle_tree_pend.clear();
        let mut ref_tree_main = Vec::new();
        let mut ref_tree_sun_only = Vec::new();
        let mut ref_tree_boxes = Vec::new();
        let mut ref_tree_sun_boxes = Vec::new();
        let mut ref_tree_sec = Vec::new();
        let mut tree_sec_pending = vec![false; local_trees.len()];
        for (i, plant) in local_trees.iter().enumerate() {
            let tier = oracle_tree_tiers[i];
            let cover = oracle_idx.cover(&ref_proj, tier, oracle_tree_ret.admitted[i]);
            let pbox = tree_box(plant);
            if cover.admitted {
                oracle_tree_pend.admitted[i] = true;
                oracle_tree_pend.sink[i] = cover.sink;
                let in_view = pbox.is_none_or(|b| b.overlaps_clip(cull));
                let corr = in_view && oracle_tree_ret.drawn[i] && has_history;
                let ps = if corr {
                    oracle_tree_ret.sink[i]
                } else {
                    cover.sink
                };
                let inst = Instance::new(plant, corr, cover, ps);
                let caster =
                    Caster::new(pbox, oracle_idx.crown_m(tier)).with_receivers(Some(&receivers));
                if in_view {
                    oracle_tree_pend.draw(i, cover);
                    ref_tree_main.push(inst);
                    ref_tree_boxes.push(caster);
                } else {
                    ref_tree_sun_only.push(inst);
                    ref_tree_sun_boxes.push(caster);
                }
            }
            let scover = oracle_idx.cover(&ref_sproj, tier, oracle_tree_sec[i]);
            if scover.admitted {
                tree_sec_pending[i] = true;
                if pbox.is_none_or(|b| b.overlaps_clip(sec_cull)) {
                    ref_tree_sec.push(Instance::new(plant, false, scover, scover.sink));
                }
            }
        }
        ref_tree_main.extend_from_slice(&ref_tree_sun_only);
        ref_tree_boxes.extend_from_slice(&ref_tree_sun_boxes);
        oracle_tree_ret.commit(&oracle_tree_pend);
        oracle_tree_sec = tree_sec_pending;

        oracle_imp_pend.clear();
        let mut ref_imp_main = Vec::new();
        let mut ref_imp_shadow = Vec::new();
        let mut ref_imp_receives = Vec::new();
        let mut ref_imp_sec = Vec::new();
        let mut imp_sec_pending = vec![false; local_trees.len()];
        for (i, plant) in local_trees.iter().enumerate() {
            let tier = oracle_imp_tiers[i];
            let px = ref_proj[tier.slot as usize];
            let cover = oracle_idx.cover(&ref_proj, tier, oracle_imp_ret.admitted[i]);
            let rest = impostor_rest_box(plant, table.pivot_m, half).expect("impostor box");
            if let Some(role) = impostor_role((!px.is_nan()).then_some(cover), true, true) {
                if role.admitted {
                    oracle_imp_pend.admitted[i] = true;
                    oracle_imp_pend.sink[i] = 1.0;
                }
                if role.casts {
                    let caster = Caster::new(Some(rest), oracle_idx.crown_m(tier))
                        .with_receivers(Some(&receivers));
                    ref_imp_receives.push(caster.receives);
                    let (tri, weights) =
                        select_octahedral_triangle(&table, sun_dir.to_array(), plant.yaw_degrees);
                    ref_imp_shadow.push(ImpostorInstanceGpu::from_prepared(
                        &PreparedPlant::impostor(plant, table.pivot_m, rest),
                        tri,
                        weights,
                        false,
                        cover,
                    ));
                }
                if role.admitted && rest.overlaps_clip(cull) {
                    let pivot = Vec3::from_array(plant.root) + Vec3::Y * (4.5 * plant.scale);
                    let to_eye = (eye - pivot).normalize_or_zero();
                    let (tri, weights) =
                        select_octahedral_triangle(&table, to_eye.to_array(), plant.yaw_degrees);
                    ref_imp_main.push(ImpostorInstanceGpu::from_prepared(
                        &PreparedPlant::impostor(plant, table.pivot_m, rest),
                        tri,
                        weights,
                        oracle_imp_ret.drawn[i] && has_history,
                        cover,
                    ));
                    oracle_imp_pend.draw(i, cover);
                }
            }
            let spx = ref_sproj[tier.slot as usize];
            let scover = oracle_idx.cover(&ref_sproj, tier, oracle_imp_sec[i]);
            if !spx.is_nan() && scover.admitted {
                imp_sec_pending[i] = true;
                if rest.overlaps_clip(sec_cull) {
                    let pivot = Vec3::from_array(plant.root) + Vec3::Y * (4.5 * plant.scale);
                    let to_eye = (sec_eye - pivot).normalize_or_zero();
                    let (tri, weights) =
                        select_octahedral_triangle(&table, to_eye.to_array(), plant.yaw_degrees);
                    ref_imp_sec.push(ImpostorInstanceGpu::from_prepared(
                        &PreparedPlant::impostor(plant, table.pivot_m, rest),
                        tri,
                        weights,
                        false,
                        scover,
                    ));
                }
            }
        }
        oracle_imp_ret.commit(&oracle_imp_pend);
        oracle_imp_sec = imp_sec_pending;

        // 2) Run reduced and full arms through production *StageState
        let run_arm = |idx: &TierIndex,
                       covers: &mut [GeometryStageState],
                       trees: &mut GeometryStageState,
                       imp: &mut ImpostorStageState| {
            let mut stats = FoliageStagingStats::default();
            let tf = TierFrame::from_view(idx, RadialView::new(vp, REF_H, eye.to_array()));
            let sv = StageView {
                cull,
                tiers: tf,
                bypass_culling: false,
                pad: 0.0,
            };
            let stf = TierFrame::from_view(idx, RadialView::new(sec_vp, REF_H, sec_eye.to_array()));
            let ssv = StageView {
                cull: sec_cull,
                tiers: stf,
                bypass_culling: false,
                pad: 0.0,
            };
            let mut cover_main = Vec::new();
            let mut cover_sec = Vec::new();
            for st in covers.iter_mut() {
                st.stage_main(sv, true, has_history, Some(&receivers), &mut stats);
                st.stage_secondary_slot(0, ssv, true, &mut stats);
                cover_main.extend_from_slice(st.main_uploaded_slice());
                cover_sec.extend_from_slice(st.secondary_uploaded_slice(0));
                st.submitted(&mut stats);
            }
            trees.stage_main(sv, true, has_history, Some(&receivers), &mut stats);
            trees.stage_secondary_slot(0, ssv, true, &mut stats);
            let tree_main = trees.main_uploaded_slice().to_vec();
            let tree_sec = trees.secondary_uploaded_slice(0).to_vec();
            let tree_receives: Vec<bool> = trees.caster_boxes.iter().map(|c| c.receives).collect();
            trees.submitted(&mut stats);

            imp.stage_main(
                eye,
                cull,
                true,
                0.0,
                false,
                has_history,
                true,
                sun_dir.to_array(),
                Some(&receivers),
                tf,
                &mut stats,
            );
            imp.stage_secondary_slot(0, sec_eye, sec_cull, true, 0.0, false, stf, &mut stats);
            let imp_main = imp.main_uploaded_slice().to_vec();
            let imp_shadow = imp.shadow_uploaded_slice().to_vec();
            let imp_sec = imp.secondary_uploaded_slice(0).to_vec();
            let imp_receives: Vec<bool> =
                imp.shadow_boxes.iter().map(|b| b.caster.receives).collect();
            imp.submitted(&mut stats);

            (
                stats,
                cover_main,
                cover_sec,
                tree_main,
                tree_sec,
                tree_receives,
                imp_main,
                imp_shadow,
                imp_sec,
                imp_receives,
            )
        };

        let (
            red_stats,
            red_c_main,
            red_c_sec,
            red_t_main,
            red_t_sec,
            red_t_rec,
            red_i_main,
            red_i_sh,
            red_i_sec,
            red_i_rec,
        ) = run_arm(&red_idx, &mut red_cover, &mut red_trees, &mut red_imp);
        let (
            full_stats,
            full_c_main,
            full_c_sec,
            full_t_main,
            full_t_sec,
            full_t_rec,
            full_i_main,
            full_i_sh,
            full_i_sec,
            full_i_rec,
        ) = run_arm(&full_idx, &mut full_cover, &mut full_trees, &mut full_imp);

        // 3) Exhaustive-oracle ordered output parity on EVERY batch, view, atlas and caster box!
        let ref_t_rec: Vec<bool> = ref_tree_boxes.iter().map(|c| c.receives).collect();
        assert_eq!(
            full_c_main, ref_cover_main,
            "{label}: full cover main != oracle"
        );
        assert_eq!(
            red_c_main, ref_cover_main,
            "{label}: red cover main != oracle"
        );
        assert_eq!(
            full_c_sec, ref_cover_sec,
            "{label}: full cover sec != oracle"
        );
        assert_eq!(red_c_sec, ref_cover_sec, "{label}: red cover sec != oracle");
        assert_eq!(
            full_t_main, ref_tree_main,
            "{label}: full tree main != oracle"
        );
        assert_eq!(
            red_t_main, ref_tree_main,
            "{label}: red tree main != oracle"
        );
        assert_eq!(full_t_sec, ref_tree_sec, "{label}: full tree sec != oracle");
        assert_eq!(red_t_sec, ref_tree_sec, "{label}: red tree sec != oracle");
        assert_eq!(
            full_t_rec, ref_t_rec,
            "{label}: full tree caster receives != oracle"
        );
        assert_eq!(
            red_t_rec, ref_t_rec,
            "{label}: red tree caster receives != oracle"
        );
        assert_eq!(
            full_i_main, ref_imp_main,
            "{label}: full imp main != oracle"
        );
        assert_eq!(red_i_main, ref_imp_main, "{label}: red imp main != oracle");
        assert_eq!(
            full_i_sh, ref_imp_shadow,
            "{label}: full imp shadow != oracle"
        );
        assert_eq!(
            red_i_sh, ref_imp_shadow,
            "{label}: red imp shadow != oracle"
        );
        assert_eq!(full_i_sec, ref_imp_sec, "{label}: full imp sec != oracle");
        assert_eq!(red_i_sec, ref_imp_sec, "{label}: red imp sec != oracle");
        assert_eq!(
            full_i_rec, ref_imp_receives,
            "{label}: full imp receives != oracle"
        );
        assert_eq!(
            red_i_rec, ref_imp_receives,
            "{label}: red imp receives != oracle"
        );

        assert_eq!(full_stats.placements_derived, 0);
        if label == "off-trail" {
            assert!(
                !full_c_main.is_empty(),
                "off-trail turn must reveal actual resident off-trail near detail"
            );
        }
        if label == "held-1" {
            assert!(
                !full_t_sec.is_empty() || !full_i_sec.is_empty(),
                "mirror-only neighbour must appear in secondary view"
            );
        }
        if label == "held-settled" || label == "return-settled" {
            assert_eq!(
                full_stats.plants_tested, 0,
                "{label}: settled plants_tested != 0"
            );
            assert_eq!(
                full_stats.distinct_entries_visited, 0,
                "{label}: settled distinct_entries_visited != 0"
            );
            assert_eq!(
                full_stats.secondary_entry_visits, 0,
                "{label}: settled secondary != 0"
            );
            assert_eq!(
                full_stats.main_entry_visits, 0,
                "{label}: settled main != 0"
            );
            assert_eq!(full_stats.sun_entry_visits, 0, "{label}: settled sun != 0");
            assert_eq!(full_stats.groups_visited, 0, "{label}: settled groups != 0");
        } else {
            // Adding 126,000 remote sites (378,000 tier entries) adds ZERO entry visits!
            assert_eq!(
                full_stats.distinct_entries_visited, red_stats.distinct_entries_visited,
                "{label}: remote cells added distinct entry visits ({} vs {})",
                full_stats.distinct_entries_visited, red_stats.distinct_entries_visited
            );
            assert_eq!(
                full_stats.plants_tested, red_stats.plants_tested,
                "{label}: remote cells added plants_tested ({} vs {})",
                full_stats.plants_tested, red_stats.plants_tested
            );
            assert!(
                full_stats.distinct_entries_visited < full_entries as u64,
                "{label}: visited more entries than stand contains"
            );
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies off-frustum impostor hysteresis, ReceiversKey without environment, discarded+absent secondary commit, and secondary distinct visits"
)]
fn foliage_staging_edge_cases_hysteresis_receivers_and_discarded_absent() {
    let table = test_crown_table();
    let band = FoliageDetailBand {
        min_proj_px: 180.0,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 6.0,
        crown_height_m: 10.0,
        crown_pivot_y_m: 4.5,
    };

    // 1) Off-frustum impostor hysteresis (Finding 3):
    // 40 near plants near z=+20 and 40 far plants near z=-90 so the BVH puts the far plants in a
    // separate off-frustum subtree with max_possible_px < 0.5 * max_admit_px on Frame 1.
    let mut imp_plants = Vec::with_capacity(80);
    for i in 0_u64..40 {
        imp_plants.push(FoliageInstance {
            id: 9000 + i,
            root: [
                -10.0 + (i % 8) as f32 * 2.5,
                0.0,
                20.0 + (i / 8) as f32 * 2.5,
            ],
            scale: 1.0,
            yaw_degrees: 0.0,
        });
    }
    for i in 0_u64..40 {
        imp_plants.push(FoliageInstance {
            id: 9100 + i,
            root: [(i % 8) as f32 * 0.2, 0.0, -90.0 - (i / 8) as f32 * 0.2],
            scale: 1.0,
            yaw_degrees: 0.0,
        });
    }
    let (idx, mut all_t) = TierIndex::build([
        (
            imp_plants.as_slice(),
            TierSource::Geometry {
                band,
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            imp_plants.as_slice(),
            TierSource::Impostor {
                crown_height_m: 10.0,
                crown_pivot_y_m: 4.5,
                max_proj_px: 180.0,
                hysteresis_px: 6.0,
                transition_band_px: (170.0, 180.0),
            },
        ),
    ])
    .expect("valid tiers");
    let imp_tiers = all_t.pop().expect("imp tiers");
    let geom_tiers = all_t.pop().expect("geom tiers");

    let half = table.max_half_extent_m();
    let imp_prepared: Vec<PreparedPlant> = imp_plants
        .iter()
        .map(|p| {
            let rest = impostor_rest_box(p, table.pivot_m, half).expect("rest box");
            PreparedPlant::impostor(p, table.pivot_m, rest)
        })
        .collect();
    let mut imp = ImpostorStageState::new(imp_prepared, Arc::clone(&table), true, 1);
    imp.set_tiers(imp_tiers.clone(), &idx, vec![true; imp_plants.len()]);

    let geom_prepared: Vec<PreparedPlant> = imp_plants
        .iter()
        .map(|p| PreparedPlant::geometry(p, Some(plant_box(p))))
        .collect();
    let mut geom = GeometryStageState::new(geom_prepared, Some(band), true, 1);
    geom.set_tiers(geom_tiers.clone(), &idx);

    let mut oracle = ReferenceOracle::new(
        imp_plants.clone(),
        Arc::clone(&table),
        idx.clone(),
        geom_tiers,
        imp_tiers,
    );

    // Frame 1: secondary eye at (0, -2, 0) looking +Z (far subtree at z=-90 is off-frustum and ~72 px < 93 px).
    let main_eye = Vec3::new(0.0, 4.5, 0.0);
    let main_vp = camera_vp(main_eye, std::f32::consts::PI, 0.0);
    let main_cull = foliage_cull_volume(main_vp, EXTENT);
    let sec_eye_1 = Vec3::new(0.0, -2.0, 0.0);
    let sec_vp_1 = camera_vp(sec_eye_1, std::f32::consts::PI, 0.0);
    let sec_cull_1 = foliage_cull_volume(sec_vp_1, EXTENT);
    let mut stats = FoliageStagingStats::default();
    let tf = TierFrame::from_view(&idx, RadialView::new(main_vp, REF_H, main_eye.to_array()));
    let stf1 = TierFrame::from_view(&idx, RadialView::new(sec_vp_1, REF_H, sec_eye_1.to_array()));
    imp.stage_main(
        main_eye,
        main_cull,
        true,
        0.0,
        false,
        false,
        true,
        [0.0, 1.0, 0.0],
        None,
        tf,
        &mut stats,
    );
    imp.stage_secondary_slot(0, sec_eye_1, sec_cull_1, true, 0.0, false, stf1, &mut stats);
    drop(oracle.stage_main(
        main_eye,
        main_vp,
        [0.0, 0.0],
        [0.0, 1.0, 0.0],
        false,
        false,
        true,
    ));
    let (_, ref_i_sec1) = oracle.stage_secondary(sec_eye_1, sec_vp_1, [0.0, 0.0], false);
    assert_eq!(imp.secondary_uploaded_slice(0), ref_i_sec1.as_slice());
    imp.submitted(&mut stats);
    oracle.submitted();

    // Frame 2: secondary slot switches to (0, 4.5, -54.5) looking -Z at the z=-90 plants
    // (~183 px in [180, 186] hysteresis band!). Must match exhaustive oracle (retained=true).
    let sec_eye_2 = Vec3::new(0.0, 4.5, -54.5);
    let sec_vp_2 = camera_vp(sec_eye_2, 0.0, 0.0);
    let sec_cull_2 = foliage_cull_volume(sec_vp_2, EXTENT);
    let mut stats2 = FoliageStagingStats::default();
    let stf2 = TierFrame::from_view(&idx, RadialView::new(sec_vp_2, REF_H, sec_eye_2.to_array()));
    // Main view unchanged -> 0 main visits, secondary misses -> distinct_entries_visited must be > 0!
    imp.stage_main(
        main_eye,
        main_cull,
        true,
        0.0,
        false,
        true,
        true,
        [0.0, 1.0, 0.0],
        None,
        tf,
        &mut stats2,
    );
    imp.stage_secondary_slot(
        0,
        sec_eye_2,
        sec_cull_2,
        true,
        0.0,
        false,
        stf2,
        &mut stats2,
    );
    assert!(
        stats2.distinct_entries_visited > 0,
        "secondary-only miss must count in distinct_entries_visited"
    );
    drop(oracle.stage_main(
        main_eye,
        main_vp,
        [0.0, 0.0],
        [0.0, 1.0, 0.0],
        true,
        false,
        true,
    ));
    let (_, ref_i_sec2) = oracle.stage_secondary(sec_eye_2, sec_vp_2, [0.0, 0.0], false);
    assert!(
        !ref_i_sec2.is_empty(),
        "frame 2 must admit z=-90 impostors via retained hysteresis"
    );
    assert_eq!(
        imp.secondary_uploaded_slice(0),
        ref_i_sec2.as_slice(),
        "off-frustum impostor hysteresis must match exhaustive oracle on secondary slot switch"
    );
    imp.submitted(&mut stats2);
    oracle.submitted();

    // 2) ReceiversKey with frame.environment == None (Finding 4):
    // Camera held looking -Z; off-camera tree at West (-20, 0, -10). Sun rotates from East (+X)
    // to West (-X) while toward_sun stays [0, 1, 0] (no AtmospherePrepared).
    let west_tree = FoliageInstance {
        id: 9500,
        root: [-22.0, 0.0, -10.0],
        scale: 1.0,
        yaw_degrees: 0.0,
    };
    let (w_idx, mut w_t) = TierIndex::build([
        (
            std::slice::from_ref(&west_tree),
            TierSource::Geometry {
                band: FoliageDetailBand {
                    min_proj_px: 10.0,
                    max_proj_px: f32::INFINITY,
                    hysteresis_px: 2.0,
                    crown_height_m: 10.0,
                    crown_pivot_y_m: 4.5,
                },
                crossover_px: None,
                dispersion: None,
            },
        ),
        (
            std::slice::from_ref(&west_tree),
            TierSource::Impostor {
                crown_height_m: 10.0,
                crown_pivot_y_m: 4.5,
                max_proj_px: 10.0,
                hysteresis_px: 2.0,
                transition_band_px: (8.0, 10.0),
            },
        ),
    ])
    .expect("valid west tiers");
    let w_imp_t = w_t.pop().expect("w imp");
    let w_geom_t = w_t.pop().expect("w geom");
    let mut w_geom = GeometryStageState::new(
        vec![PreparedPlant::geometry(
            &west_tree,
            Some(plant_box(&west_tree)),
        )],
        Some(band),
        true,
        1,
    );
    w_geom.set_tiers(w_geom_t, &w_idx);
    let w_rest = impostor_rest_box(&west_tree, table.pivot_m, half).expect("w rest");
    let mut w_imp = ImpostorStageState::new(
        vec![PreparedPlant::impostor(&west_tree, table.pivot_m, w_rest)],
        Arc::clone(&table),
        true,
        1,
    );
    w_imp.set_tiers(w_imp_t, &w_idx, vec![true]);

    let cam_eye = Vec3::new(0.0, 2.0, 0.0);
    let cam_vp = camera_vp(cam_eye, 0.0, 0.0);
    let cam_finite_vp = finite_camera_vp(cam_eye, 0.0, 0.0);
    let cam_cull = foliage_cull_volume(cam_vp, EXTENT);
    let w_tf = TierFrame::from_view(&w_idx, RadialView::new(cam_vp, REF_H, cam_eye.to_array()));
    let w_sv = StageView {
        cull: cam_cull,
        tiers: w_tf,
        bypass_culling: false,
        pad: 0.0,
    };
    let sun_east = SunCasterVolume::from_projection(
        cam_finite_vp,
        Vec3::new(0.85, 0.25, 0.0).normalize().to_array(),
    );
    let sun_west = SunCasterVolume::from_projection(
        cam_finite_vp,
        Vec3::new(-0.85, 0.25, 0.0).normalize().to_array(),
    );
    let mut rs = FoliageStagingStats::default();
    w_geom.stage_main(w_sv, true, false, Some(&sun_east), &mut rs);
    w_imp.stage_main(
        cam_eye,
        cam_cull,
        true,
        0.0,
        false,
        false,
        true,
        [0.0, 1.0, 0.0],
        Some(&sun_east),
        w_tf,
        &mut rs,
    );
    w_geom.submitted(&mut rs);
    w_imp.submitted(&mut rs);
    // Settle on Sun East
    w_geom.stage_main(w_sv, true, true, Some(&sun_east), &mut rs);
    w_imp.stage_main(
        cam_eye,
        cam_cull,
        true,
        0.0,
        false,
        true,
        true,
        [0.0, 1.0, 0.0],
        Some(&sun_east),
        w_tf,
        &mut rs,
    );
    w_geom.submitted(&mut rs);
    w_imp.submitted(&mut rs);
    assert!(
        !w_geom.caster_boxes[0].receives && !w_imp.shadow_boxes[0].caster.receives,
        "west tree must not receive when Sun is in East"
    );

    // Rotate Sun to West with camera held AND toward_sun still [0, 1, 0] (frame.environment == None)
    let mut rs_west = FoliageStagingStats::default();
    w_geom.stage_main(w_sv, true, true, Some(&sun_west), &mut rs_west);
    w_imp.stage_main(
        cam_eye,
        cam_cull,
        true,
        0.0,
        false,
        true,
        true,
        [0.0, 1.0, 0.0],
        Some(&sun_west),
        w_tf,
        &mut rs_west,
    );
    assert!(
        w_geom.caster_boxes[0].receives && w_imp.shadow_boxes[0].caster.receives,
        "ReceiversKey must update caster.receives when SunCasterVolume changes even with environment == None"
    );
    assert!(
        rs_west.sun_entry_visits >= 2
            && rs_west.plants_tested >= 2
            && rs_west.distinct_entries_visited >= 2,
        "ReceiversKey-miss scan must count in sun_entry_visits, plants_tested and distinct_entries_visited"
    );

    // 3) Discarded secondary stage followed by absent frame (Finding 5):
    let eye_x = Vec3::new(0.0, 4.5, 40.0); // z=-90 plants far (~48 px, not admitted by geom band >=120)
    let vp_x = camera_vp(eye_x, 0.0, 0.0);
    let cull_x = foliage_cull_volume(vp_x, EXTENT);
    let tf_x = TierFrame::from_view(&idx, RadialView::new(vp_x, REF_H, eye_x.to_array()));
    let sv_x = StageView {
        cull: cull_x,
        tiers: tf_x,
        bypass_culling: false,
        pad: 0.0,
    };

    let eye_y = Vec3::new(0.0, 4.5, -56.0); // z=-90 plants at d=34m (~191 px, admitted by geom band >=180)
    let vp_y = camera_vp(eye_y, 0.0, 0.0);
    let cull_y = foliage_cull_volume(vp_y, EXTENT);
    let tf_y = TierFrame::from_view(&idx, RadialView::new(vp_y, REF_H, eye_y.to_array()));
    let sv_y = StageView {
        cull: cull_y,
        tiers: tf_y,
        bypass_culling: false,
        pad: 0.0,
    };

    // d=36.5m -> ~177.9 px in [174, 180) hysteresis band (admitted ONLY if View Y was committed!)
    let eye_yp = Vec3::new(0.0, 4.5, -53.5);
    let vp_yp = camera_vp(eye_yp, 0.0, 0.0);
    let cull_yp = foliage_cull_volume(vp_yp, EXTENT);
    let tf_yp = TierFrame::from_view(&idx, RadialView::new(vp_yp, REF_H, eye_yp.to_array()));
    let sv_yp = StageView {
        cull: cull_yp,
        tiers: tf_yp,
        bypass_culling: false,
        pad: 0.0,
    };

    let mut ds = FoliageStagingStats::default();
    // Frame 1: View X submitted
    geom.stage_secondary_slot(0, sv_x, true, &mut ds);
    geom.submitted(&mut ds);
    // Frame 2: View Y staged and DISCARDED (no submitted()!)
    geom.stage_secondary_slot(0, sv_y, true, &mut ds);
    // Frame 3: slot 0 absent and submitted
    geom.mark_secondary_absent(0);
    geom.submitted(&mut ds);
    // Frame 4: View Y staged and SUBMITTED (must commit View Y into retained!)
    geom.stage_secondary_slot(0, sv_y, true, &mut ds);
    geom.submitted(&mut ds);
    // Frame 5: View Y' inside [114, 120) hysteresis band MUST admit z=-90 plants!
    let (_, count_yp) = geom.stage_secondary_slot(0, sv_yp, true, &mut ds);
    assert!(
        count_yp > 0,
        "after discarded View Y -> absent -> submitted View Y, retained hysteresis must admit View Y'"
    );
}
