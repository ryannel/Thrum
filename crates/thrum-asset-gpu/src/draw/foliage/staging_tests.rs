//! Device-free tests for VEGETATION WP5: prepared placements, spatial candidate discovery,
//! sparse history, dirty-checked instance buffer writes and exhaustive-selection parity.

use std::sync::Arc;

use glam::{Mat4, Vec3};
use thrum_render::contribution::ShadowBounds;

use crate::FoliageStagingStats;
use crate::foliage::{
    Cover, CrownView, CrownViewTable, DetailThresholds, FOLIAGE_REFERENCE_HEIGHT_PX,
    FoliageDetailBand, FoliageInstance, PlantTier, RadialView, TierIndex, TierSource,
    foliage_cull_volume, plant_phase, select_octahedral_triangle, wind_displacement_bound,
};

use super::impostor::{ImpostorInstanceGpu, impostor_rest_box, impostor_role};
use super::select::test_select::PlantHistory;
use super::select::{StageView, TierFrame};
use super::spatial::PreparedPlant;
use super::stage_state::{GeometryStageState, ImpostorStageState};
use super::{Caster, Instance};

const EXTENT: [f32; 2] = [1280.0, 720.0];
const REF_H: f32 = FOLIAGE_REFERENCE_HEIGHT_PX;

fn camera_vp(eye: Vec3, yaw: f32, pitch: f32) -> [[f32; 4]; 4] {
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

/// Minimal valid 18-view octahedral crown table for device-free impostor staging tests.
fn test_crown_table() -> Arc<CrownViewTable> {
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

fn plant_box(plant: &FoliageInstance) -> ShadowBounds {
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
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to [0, 1] before rounding to unorm16"
    )]
    fn geom_instance(
        plant: &FoliageInstance,
        corresponds: bool,
        cover: Cover,
        previous_sink: f32,
    ) -> Instance {
        let u = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Instance {
            model: plant.placement().transform,
            phase: plant_phase(plant.id),
            history_flag: if corresponds { 1.0 } else { 0.0 },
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
            view_weights: [weights[0], weights[1], weights[2], 0.0],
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
            let inst = Self::geom_instance(plant, corr, cover, prev_sink);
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
                g_sec.push(Self::geom_instance(plant, false, cover, cover.sink));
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
        .map(|p| PreparedPlant::geometry(p, Some(plant_box(p))))
        .collect();
    let half = table.max_half_extent_m();
    let imp_prepared: Vec<PreparedPlant> = plants
        .iter()
        .map(|p| {
            let b = impostor_rest_box(p, table.pivot_m, half).expect("box");
            PreparedPlant::impostor(p, table.pivot_m, b)
        })
        .collect();

    let mut geom = GeometryStageState::new(geom_prepared, Some(geom_band), true, 1);
    geom.set_tiers(geom_tiers.clone(), &index);
    let mut imp = ImpostorStageState::new(imp_prepared, Arc::clone(&table), true, 1);
    imp.set_tiers(imp_tiers.clone(), &index, vec![true; plants.len()]);

    let mut oracle =
        ReferenceOracle::new(plants.clone(), table, index.clone(), geom_tiers, imp_tiers);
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
        // (2a) Second identical frame (main history_flag flips 0 -> 1)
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

        let g_out = geom.stage_main(sv, g_cell_vis, has_history, step.sun, None, &mut stats);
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
        let out = geom.stage_main(sv, true, has_history, [0.0, 1.0, 0.0], None, &mut stats);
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
    reason = "full 126k-site / 378k-entry generated forest staging oracle"
)]
fn foliage_staging_forest_remote_cells_add_zero_visits_and_match_exhaustive_oracle() {
    // WP5.3: 126,041+ distinct sites, 355,630+ tier entries split below 65,536 per batch,
    // comparing reduced (local only) vs full (local + remote wholly-rejectable noncasting cover)
    // across held, travelling, off-trail (actual near detail) and return frames.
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

    let bands = [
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

    let build_arm = |full: bool| {
        let mut batches_plants: Vec<(Vec<FoliageInstance>, FoliageDetailBand)> = Vec::new();
        let mut chunk0 = local_cover.clone();
        if full {
            chunk0.extend(make_remote_chunk(0));
        }
        for band in bands {
            batches_plants.push((chunk0.clone(), band));
        }
        if full {
            for c in 1..3 {
                let remote = make_remote_chunk(c);
                for band in bands {
                    batches_plants.push((remote.clone(), band));
                }
            }
        }
        let tier_inputs: Vec<(&[FoliageInstance], TierSource)> = batches_plants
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
        let (index, all_tiers) = TierIndex::build(tier_inputs).expect("valid forest tiers");
        let states: Vec<GeometryStageState> = batches_plants
            .iter()
            .zip(all_tiers)
            .map(|((p, b), t)| {
                let prepared: Vec<PreparedPlant> = p
                    .iter()
                    .map(|plant| {
                        let bx = ShadowBounds::new(
                            [plant.root[0] - 0.5, plant.root[1], plant.root[2] - 0.5],
                            [
                                plant.root[0] + 0.5,
                                plant.root[1] + 0.7,
                                plant.root[2] + 0.5,
                            ],
                        );
                        PreparedPlant::geometry(plant, bx)
                    })
                    .collect();
                let mut st = GeometryStageState::new(prepared, Some(*b), false, 1);
                st.set_tiers(t, &index);
                st
            })
            .collect();
        let total_entries: usize = batches_plants.iter().map(|(p, _)| p.len()).sum();
        (index, states, total_entries)
    };

    let (red_idx, mut red_states, red_entries) = build_arm(false);
    let (full_idx, mut full_states, full_entries) = build_arm(true);
    assert!(
        full_entries >= 355_630,
        "full arm entries {full_entries} < 355,630"
    );
    assert!(red_entries < full_entries);

    // Route: held (3 frames to settle), travelling, off-trail (revealing off-trail cover!), return + settle.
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
        let has_history = step_idx > 0;

        let mut red_stats = FoliageStagingStats::default();
        let red_tf = TierFrame::from_view(&red_idx, RadialView::new(vp, REF_H, eye.to_array()));
        let red_sv = StageView {
            cull,
            tiers: red_tf,
            bypass_culling: false,
            pad: 0.0,
        };
        let mut red_drawn = Vec::new();
        for st in &mut red_states {
            st.stage_main(
                red_sv,
                true,
                has_history,
                [0.0, 1.0, 0.0],
                None,
                &mut red_stats,
            );
            red_drawn.extend_from_slice(st.main_uploaded_slice());
            st.submitted(&mut red_stats);
        }

        let mut full_stats = FoliageStagingStats::default();
        let full_tf = TierFrame::from_view(&full_idx, RadialView::new(vp, REF_H, eye.to_array()));
        let full_sv = StageView {
            cull,
            tiers: full_tf,
            bypass_culling: false,
            pad: 0.0,
        };
        let mut full_drawn = Vec::new();
        for st in &mut full_states {
            st.stage_main(
                full_sv,
                true,
                has_history,
                [0.0, 1.0, 0.0],
                None,
                &mut full_stats,
            );
            full_drawn.extend_from_slice(st.main_uploaded_slice());
            st.submitted(&mut full_stats);
        }

        // Exact ordered output parity between full and reduced (and off-trail actually draws near cover!)
        assert_eq!(
            full_drawn, red_drawn,
            "{label}: full vs reduced staged output mismatch"
        );
        assert_eq!(full_stats.placements_derived, 0);
        if label == "off-trail" {
            assert!(
                !full_drawn.is_empty(),
                "off-trail turn must reveal actual resident off-trail near detail"
            );
        }
        if label == "held-settled" || label == "return-settled" {
            assert_eq!(
                full_stats.plants_tested, 0,
                "{label}: settled frame must visit 0 entries"
            );
            assert_eq!(full_stats.distinct_entries_visited, 0);
            assert_eq!(full_stats.groups_visited, 0);
        } else {
            // Adding 126,000 remote sites (378,000 tier entries) adds ZERO entry visits!
            assert_eq!(
                full_stats.distinct_entries_visited, red_stats.distinct_entries_visited,
                "{label}: remote cells added entry visits ({} vs {})",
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
