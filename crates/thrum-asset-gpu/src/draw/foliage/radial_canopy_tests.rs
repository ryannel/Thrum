//! Canopy shade across centimetre steps and turns (WP21): production CPU staging of a tall
//! multi-part canopy tree beside the eye, distant lateral sentinels and a seeded stand, for the
//! main view's Sun casters. No device is opened.
//!
//! Each fixture also evaluates the pre-WP21 planar `clip.w` size, to show that it crosses the
//! cases the old calculation got wrong.

use glam::{Mat4, Vec3};
use thrum_render::contribution::ShadowBounds;

use super::Caster;
use super::impostor::impostor_role;
use super::select::test_select::{BandedPlants, PlantHistory};
use super::select::{CasterVolume, StageView, TierFrame, sun_pass_runs};
use super::tier_fixture::{Ladder, geometry, impostor};
use crate::foliage::{
    DEFAULT_CROSSOVER_FRACTION, DetailThresholds, FoliageDetailBand, FoliageInstance, RadialView,
    foliage_cull_volume, projected_height_px,
};

const VIEWPORT_H: f32 = 720.0;
const EYE_Y: f32 = 1.7;
/// Canopy thresholds: a 20 m crown is Full within about 41.6 m.
const CANOPY: DetailThresholds = DetailThresholds {
    full_px: 300.0,
    transition_high_px: 150.0,
    transition_low_px: 100.0,
    hysteresis_px: 10.0,
};
/// The parts of one 48 m conifer, each its own banded batch: (crown height, pivot height).
const PARTS: [(f32, f32); 3] = [(20.0, 10.0), (16.0, 22.0), (20.0, 34.0)];
/// Horizontal distance of the close canopy tree to the side of the trail.
const CLOSE_SIDE_M: f32 = 9.4;
/// Planar depths of the close tree's pivots across the walk, in 1–6 cm steps, through the
/// pre-WP21 dropout plane at `clip.w = 0.05`.
const WALK: [f32; 15] = [
    0.20, 0.16, 0.13, 0.097, 0.087, 0.06, 0.039, 0.029, 0.01, 0.0, -0.03, -0.06, -0.10, -0.14,
    -0.20,
];

fn tree(id: u64, root: [f32; 3]) -> FoliageInstance {
    FoliageInstance {
        id,
        root,
        scale: 1.0,
        yaw_degrees: 0.0,
    }
}

/// World box of one 48 m tree, 6 m across.
fn tree_box(plant: &FoliageInstance) -> Option<ShadowBounds> {
    let [x, y, z] = plant.root;
    ShadowBounds::new([x - 3.0, y, z - 3.0], [x + 3.0, y + 48.0, z + 3.0])
}

/// Camera at `eye` facing `yaw` radians clockwise from -Z seen from above, pitched up by
/// `pitch`. Returns the unjittered world-to-clip matrix.
fn camera(eye: Vec3, yaw: f32, pitch: f32) -> Mat4 {
    let forward = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60_f32.to_radians(),
        16.0 / 9.0,
        0.1,
    ) * glam::camera::rh::view::look_at_mat4(eye, eye + forward, Vec3::Y)
}

/// Tiers of each part's ladder: Full, Reduced, then the crown impostor.
const FULL: usize = 0;
const REDUCED: usize = 1;
const IMPOSTOR: usize = 2;

/// Pre-WP21 projected height: planar `clip.w`, infinite at or inside 0.05 m.
fn planar_px(m: Mat4, pivot: Vec3, crown_m: f32) -> f32 {
    let w = (m * pivot.extend(1.0)).w;
    if w <= 0.05 {
        return f32::INFINITY;
    }
    crown_m * 0.5 * VIEWPORT_H * m.row(1).truncate().length() / w
}

/// The pre-WP21 band test, which refused an infinite size even for Full.
fn planar_admits(band: FoliageDetailBand, px: f32) -> bool {
    px >= band.min_proj_px && px < band.max_proj_px
}

/// A stand of multi-part trees. Each part measures its own crown, so the parts are tiered
/// as distinct plant IDs (one tier index refuses two crown references under one ID).
struct Stand {
    plants: Vec<FoliageInstance>,
    boxes: Vec<Option<ShadowBounds>>,
    parts: Vec<Vec<FoliageInstance>>,
    ladder: Ladder,
}

impl Stand {
    fn new(plants: Vec<FoliageInstance>) -> Self {
        let boxes = plants.iter().map(tree_box).collect();
        let parts: Vec<Vec<FoliageInstance>> = (0..PARTS.len())
            .map(|part| {
                plants
                    .iter()
                    .map(|p| FoliageInstance {
                        id: p.id * 4 + part as u64,
                        ..*p
                    })
                    .collect()
            })
            .collect();
        let batches: Vec<_> = parts
            .iter()
            .zip(PARTS)
            .flat_map(|(plants, (crown, pivot))| {
                [
                    (
                        plants.as_slice(),
                        geometry(FoliageDetailBand::full(CANOPY, crown, pivot)),
                    ),
                    (
                        plants.as_slice(),
                        geometry(FoliageDetailBand::reduced(CANOPY, crown, pivot)),
                    ),
                    (plants.as_slice(), impostor(CANOPY, crown, pivot)),
                ]
            })
            .collect();
        let ladder = Ladder::new(&batches);
        Self {
            plants,
            boxes,
            parts,
            ladder,
        }
    }

    fn part(&self, part: usize, tier: usize) -> BandedPlants<'_> {
        BandedPlants {
            plants: &self.parts[part],
            boxes: &self.boxes,
            tiers: &self.ladder.tiers[part * 3 + tier],
            casts_shadows: true,
        }
    }

    fn frame(&self, m: Mat4, eye: Vec3) -> TierFrame<'_> {
        self.ladder.frame(RadialView::new(
            m.to_cols_array_2d(),
            VIEWPORT_H,
            eye.to_array(),
        ))
    }

    fn view(&self, m: Mat4, eye: Vec3) -> StageView<'_> {
        StageView {
            cull: foliage_cull_volume(m.to_cols_array_2d(), [1280.0, 720.0]),
            tiers: self.frame(m, eye),
            bypass_culling: false,
            pad: 0.0,
        }
    }

    /// The crown impostor's role for plant `i`, as impostor staging decides it.
    fn impostor(
        &self,
        v: StageView<'_>,
        i: usize,
        was_active: bool,
        coarse: bool,
    ) -> super::impostor::ImpostorRole {
        let plant = self.ladder.tiers[2 * 3 + IMPOSTOR][i];
        let (px, cover) = v.tiers.cover_and_px(plant, was_active);
        impostor_role((!px.is_nan()).then_some(cover), true, coarse).expect("valid size")
    }

    fn pivot(&self, i: usize, part: usize) -> Vec3 {
        Vec3::from(self.plants[i].root) + Vec3::Y * PARTS[part].1
    }
}

/// Per-part retained state of one batch, advanced the way `submitted` advances it.
struct Track(Vec<PlantHistory>);

impl Track {
    fn cold(parts: usize, plants: usize) -> Self {
        Self(vec![PlantHistory::new(plants); parts])
    }

    /// Stage every part in `v`; returns, per part, (staged, camera-visible) instance counts.
    fn stage(&mut self, stand: &Stand, tier: usize, v: StageView<'_>) -> Vec<(usize, u32)> {
        (0..PARTS.len())
            .map(|part| {
                let mut pending = PlantHistory::new(stand.plants.len());
                let s = stand.part(part, tier).select_main(
                    v,
                    true,
                    true,
                    &self.0[part],
                    &mut pending,
                    &mut crate::FoliageStagingStats::default(),
                );
                self.0[part] = pending;
                (s.instances.len(), s.visible)
            })
            .collect()
    }
}

/// An orthographic Sun layer looking straight down over a square of `width` metres.
struct Layer(Mat4);

impl CasterVolume for Layer {
    fn overlaps(&self, bounds: ShadowBounds) -> bool {
        bounds.overlaps_clip(self.0.to_cols_array_2d())
    }

    fn lateral_width_m(&self) -> f32 {
        let [x, y, _, w] = std::array::from_fn(|row| self.0.row(row));
        [w + x, w + y]
            .map(|p| 2.0 / p.truncate().length())
            .into_iter()
            .fold(f32::INFINITY, f32::min)
    }

    fn main_camera_cascade(&self) -> bool {
        false
    }
}

fn layer_over(x: f32, z: f32, width: f32) -> Layer {
    let h = width * 0.5;
    let eye = Vec3::new(x, 100.0, z);
    let view = glam::camera::rh::view::look_at_mat4(eye, eye - Vec3::Y, Vec3::NEG_Z);
    Layer(glam::camera::rh::proj::directx::orthographic(-h, h, -h, h, 0.0, 200.0) * view)
}

/// Close tree beside the trail at the origin, then 50–80 m lateral sentinels on the same
/// depth plane, on both sides.
fn trail() -> Stand {
    let mut plants = vec![tree(1, [CLOSE_SIDE_M, 0.0, 0.0])];
    for (k, side) in [50.0_f32, 65.0, 80.0, -50.0, -72.0].into_iter().enumerate() {
        plants.push(tree(10 + k as u64, [side, 0.0, 0.0]));
    }
    Stand::new(plants)
}

#[test]
fn foliage_radial_canopy_casters_hold_across_centimetre_steps_through_the_lateral_plane() {
    let stand = trail();
    let fine = layer_over(CLOSE_SIDE_M - 4.0, 0.0, 16.0);
    let mut track = Track::cold(PARTS.len(), stand.plants.len());
    let mut planar_dropped = 0;
    let mut planar_inflated = 0;
    let mut previous_sun = None;
    for (step, &depth) in WALK.iter().enumerate() {
        if step > 0 {
            let stride = WALK[step - 1] - depth;
            assert!(
                (0.0099..=0.0601).contains(&stride),
                "step {step}: {stride} m"
            );
        }
        // Walking along -Z: the tree's planar depth is eye.z - tree.z.
        let eye = Vec3::new(0.0, EYE_Y, depth);
        let m = camera(eye, 0.0, 0.0);
        let v = stand.view(m, eye);
        let staged = track.stage(&stand, FULL, v);
        let mut sun = 0;
        for (part, &(count, visible)) in staged.iter().enumerate() {
            assert_eq!(visible, 0, "depth {depth}: the canopy is off camera");
            // Exactly the close tree: zero caster drop, and no lateral sentinel inflated to Full.
            assert!(
                track.0[part].admitted[0],
                "depth {depth}: part {part} of the close tree dropped from Full"
            );
            assert_eq!(
                track.0[part].admitted[1..],
                [false; 5],
                "depth {depth}: a lateral tree gained Full"
            );
            assert_eq!(count, 1, "depth {depth}: part {part} staged count");
            let casters = &stand.part(part, FULL);
            let mut pending = PlantHistory::new(stand.plants.len());
            let s = casters.select_main(
                v,
                true,
                false,
                &track.0[part],
                &mut pending,
                &mut crate::FoliageStagingStats::default(),
            );
            sun += sun_pass_runs(
                &s.casters,
                u32::try_from(s.instances.len()).expect("count"),
                false,
                Some(&fine),
            )
            .iter()
            .map(|r| r.end - r.start)
            .sum::<u32>();

            // The pre-WP21 calculation, on the same pose.
            let band = FoliageDetailBand::full(CANOPY, PARTS[part].0, PARTS[part].1);
            if !planar_admits(band, planar_px(m, stand.pivot(0, part), PARTS[part].0)) {
                planar_dropped += 1;
            }
            for i in 1..stand.plants.len() {
                if planar_admits(band, planar_px(m, stand.pivot(i, part), PARTS[part].0)) {
                    planar_inflated += 1;
                }
            }
        }
        println!(
            "planar depth {depth:+.3} m: Sun casters {sun} in the fine layer, per part {staged:?}"
        );
        assert_eq!(sun, 3, "depth {depth}: Sun casters in the fine layer");
        assert_eq!(previous_sun.replace(sun).unwrap_or(sun), sun);
    }
    println!(
        "pre-WP21 planar: {planar_dropped} close-part drops, {planar_inflated} lateral Full inflations"
    );
    assert!(
        planar_dropped > 0 && planar_inflated > 0,
        "the walk must cross the old dropout plane"
    );
}

#[test]
fn foliage_radial_canopy_casters_keep_lateral_trees_out_of_full_near_the_plane() {
    let stand = trail();
    // From just in front of the plane to well past it, in 1 cm steps, the sentinels stay out of
    // Full while Reduced keeps them as casters.
    let mut full = Track::cold(PARTS.len(), stand.plants.len());
    let mut reduced = Track::cold(PARTS.len(), stand.plants.len());
    for cm in -20..=20 {
        let depth = cm as f32 * 0.01;
        let eye = Vec3::new(0.0, EYE_Y, depth);
        let v = stand.view(camera(eye, 0.0, 0.0), eye);
        full.stage(&stand, FULL, v);
        reduced.stage(&stand, REDUCED, v);
        for part in 0..PARTS.len() {
            for i in 1..stand.plants.len() {
                assert!(
                    !full.0[part].admitted[i],
                    "depth {depth}: sentinel {i} part {part} in Full"
                );
                assert!(
                    reduced.0[part].admitted[i],
                    "depth {depth}: sentinel {i} part {part} lost"
                );
            }
        }
    }
}

/// A seeded stand of 48 m trees from 5 m to 120 m around the eye, with the close tree and the
/// lateral sentinels.
fn seeded() -> Stand {
    let mut stand = trail();
    let mut state = 0x2101_u32;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / (1 << 24) as f32
    };
    for id in 0..60 {
        let angle = next() * std::f32::consts::TAU;
        let r = 5.0 + 115.0 * next();
        stand
            .plants
            .push(tree(100 + id, [r * angle.cos(), 0.0, r * angle.sin()]));
    }
    Stand::new(std::mem::take(&mut stand.plants))
}

#[test]
fn foliage_radial_canopy_casters_are_identical_across_camera_turns_at_a_fixed_eye() {
    let stand = seeded();
    let eye = Vec3::new(0.0, EYE_Y, 0.03);
    let mut reference = None;
    let mut planar_counts = std::collections::BTreeSet::new();
    let mut turns = 0;
    for pitch in [-0.6_f32, -0.3, 0.0, 0.3, 0.6] {
        for step in 0..48 {
            let yaw = step as f32 * 7.5_f32.to_radians();
            let m = camera(eye, yaw, pitch);
            let v = stand.view(m, eye);
            let mut selection = Vec::new();
            for tier in [FULL, REDUCED] {
                let mut track = Track::cold(PARTS.len(), stand.plants.len());
                let counts = track.stage(&stand, tier, v);
                for (part, history) in track.0.iter().enumerate() {
                    selection.push((history.admitted.clone(), counts[part].0));
                }
            }
            // The impostor batch over the crowns, casting with a paired geometry crown.
            let crown = PARTS[2].0;
            let impostor: Vec<_> = (0..stand.plants.len())
                .map(|i| {
                    let role = stand.impostor(v, i, false, true);
                    (role.casts, role.coarse)
                })
                .collect();
            let planar = (0..stand.plants.len())
                .filter(|&i| {
                    planar_admits(
                        FoliageDetailBand::full(CANOPY, crown, PARTS[2].1),
                        planar_px(m, stand.pivot(i, 2), crown),
                    )
                })
                .count();
            planar_counts.insert(planar);
            let current = (selection, impostor);
            match &reference {
                None => reference = Some(current),
                Some(first) => assert!(
                    *first == current,
                    "yaw {yaw:.3} pitch {pitch}: Sun-caster selection changed with the turn"
                ),
            }
            turns += 1;
        }
    }
    let (selection, _) = reference.expect("turns");
    let full: Vec<usize> = selection[..PARTS.len()].iter().map(|(_, n)| *n).collect();
    println!(
        "{turns} turns at a fixed eye: Full casters per part {full:?}, identical; \
         pre-WP21 planar Full crown counts {planar_counts:?}"
    );
    assert!(
        full.iter().all(|&n| n > 0),
        "the fixture must hold Full casters"
    );
    assert!(
        planar_counts.len() > 1,
        "the old calculation must vary with the turn"
    );
}

#[test]
fn foliage_radial_canopy_casters_hold_their_tier_across_centimetre_reversals() {
    // One tree behind the eye, so it is a Sun-only caster, its upper crown straddling the
    // radial Full lower edge: the bottom of the Full <-> Reduced crossover, near 44.9 m.
    let (crown, pivot_y) = PARTS[2];
    let edge_px = CANOPY.full_px * (1.0 - 0.5 * DEFAULT_CROSSOVER_FRACTION);
    let boundary = crown * 0.5 * VIEWPORT_H / 30_f32.to_radians().tan() / edge_px;
    let stand = Stand::new(vec![tree(1, [0.0, EYE_Y - pivot_y, 0.0])]);
    let eye_at = |d: f32| Vec3::new(0.0, EYE_Y, -d);
    // Look away from the tree (along -Z) while stepping 5 cm toward and away from it.
    let mut path = vec![
        boundary + 0.30,
        boundary + 0.25,
        boundary + 0.20,
        boundary + 0.15,
    ];
    for _ in 0..6 {
        path.extend([boundary + 0.025, boundary - 0.025]);
    }
    path.extend([
        boundary - 0.075,
        boundary - 0.025,
        boundary + 0.025,
        boundary + 0.075,
    ]);
    let tiers = |track: &Track, n: usize| (track.0[2].admitted[0], n);
    let (mut full, mut reduced) = (Track::cold(3, 1), Track::cold(3, 1));
    let mut full_changes = 0;
    let mut last = None;
    let mut cold_changes = 0;
    let mut last_cold = None;
    for &d in &path {
        let eye = eye_at(d);
        let v = stand.view(camera(eye, 0.0, 0.0), eye);
        let f = full.stage(&stand, FULL, v)[2];
        let r = reduced.stage(&stand, REDUCED, v)[2];
        assert_eq!((f.1, r.1), (0, 0), "the tree is behind the eye");
        let (in_full, _) = tiers(&full, f.0);
        let (in_reduced, _) = tiers(&reduced, r.0);
        assert!(
            in_full || in_reduced,
            "{d} m: the caster fell between tiers"
        );
        if last.replace(in_full).is_some_and(|was| was != in_full) {
            full_changes += 1;
        }
        // Without retained hysteresis the same path chatters.
        let cold = Track::cold(3, 1).stage(&stand, FULL, v)[2].0 > 0;
        if last_cold.replace(cold).is_some_and(|was| was != cold) {
            cold_changes += 1;
        }
        println!("radial {d:.3} m: Full {in_full}, Reduced {in_reduced}, cold Full {cold}");
    }
    assert!(
        full_changes <= 1,
        "Full chattered {full_changes} times across 5 cm reversals"
    );
    assert!(
        cold_changes >= 10,
        "the path must straddle the threshold ({cold_changes})"
    );
}

#[test]
fn foliage_radial_canopy_casters_hand_off_tiers_without_a_gap() {
    // Walk a Sun-only caster out from 20 m to 140 m and back in 5 cm steps; one radial size
    // drives Full, Reduced and a shadow-casting impostor, each with retained hysteresis.
    let (_, pivot_y) = PARTS[2];
    let stand = Stand::new(vec![tree(1, [0.0, EYE_Y - pivot_y, 0.0])]);
    let (mut full, mut reduced) = (Track::cold(3, 1), Track::cold(3, 1));
    let mut impostor = false;
    let out = (0..=2400).map(|k| 20.0 + k as f32 * 0.05);
    for d in out.clone().chain(out.rev()) {
        let eye = Vec3::new(0.0, EYE_Y, -d);
        let v = stand.view(camera(eye, 0.0, 0.0), eye);
        let f = full.stage(&stand, FULL, v)[2].0;
        let r = reduced.stage(&stand, REDUCED, v)[2].0;
        let role = stand.impostor(v, 0, impostor, false);
        impostor = role.admitted;
        assert!(f + r > 0 || role.casts, "{d:.2} m: no tier casts");
    }
}

#[test]
fn foliage_radial_canopy_casters_refuse_invalid_inputs_and_admit_the_eye_sphere_to_full() {
    let eye = Vec3::new(0.0, EYE_Y, 0.0);
    let m = camera(eye, 0.4, 0.1).to_cols_array_2d();
    let radial = RadialView::new(m, VIEWPORT_H, eye.to_array()).expect("valid view");
    let full = FoliageDetailBand::full(CANOPY, 1.0, 0.0);
    let reduced = FoliageDetailBand::reduced(CANOPY, 1.0, 0.0);
    let near = |offset: f32| radial.projected_px((eye + Vec3::X * offset).to_array(), 1.0, 1.0);
    for offset in [0.0, 0.03, 0.05] {
        let px = near(offset).expect("finite inside the eye sphere");
        assert!(px.is_infinite(), "{offset} m");
        assert!(full.admits(px, false) && full.admits(px, true));
        assert!(!reduced.admits(px, false) && !reduced.admits(px, true));
        let tiers = Stand::new(vec![tree(1, [0.0; 3])]);
        let eye_on_pivot = tiers
            .ladder
            .index
            .canonical_pivot(tiers.ladder.tiers[FULL][0]);
        let frame = TierFrame::from_view(
            &tiers.ladder.index,
            RadialView::new(m, VIEWPORT_H, eye_on_pivot),
        );
        for was in [false, true] {
            let admitted = |tier: usize| frame.cover(tiers.ladder.tiers[tier][0], was).admitted;
            assert!(admitted(FULL) && !admitted(REDUCED) && !admitted(IMPOSTOR));
        }
    }
    assert!(near(0.051).expect("finite").is_finite());
    // The radial size of a pivot behind the eye matches the same distance in front.
    assert_eq!(near(-3.0), near(3.0));
    for (pivot, crown, scale) in [
        ([f32::NAN, 0.0, 0.0], 1.0, 1.0),
        ([f32::INFINITY, 0.0, 0.0], 1.0, 1.0),
        ([1.0, 0.0, 0.0], f32::NAN, 1.0),
        ([1.0, 0.0, 0.0], 0.0, 1.0),
        ([1.0, 0.0, 0.0], -1.0, 1.0),
        ([1.0, 0.0, 0.0], 1.0, 0.0),
        ([1.0, 0.0, 0.0], 1.0, -1.0),
        ([1.0, 0.0, 0.0], -1.0, -1.0),
    ] {
        assert_eq!(
            radial.projected_px(pivot, crown, scale),
            None,
            "{pivot:?} {crown} {scale}"
        );
        assert!(projected_height_px(m, VIEWPORT_H, pivot, crown, scale).is_nan());
    }
    let mut poisoned = m;
    poisoned[3][3] = f32::NAN;
    assert_eq!(RadialView::new(poisoned, VIEWPORT_H, eye.to_array()), None);
    assert_eq!(RadialView::new(m, VIEWPORT_H, [f32::NAN, 0.0, 0.0]), None);
    assert_eq!(RadialView::new(m, 0.0, eye.to_array()), None);
    assert_eq!(RadialView::new(m, -1.0, eye.to_array()), None);
    assert_eq!(RadialView::new(m, f32::NAN, eye.to_array()), None);
    for band in [full, reduced] {
        assert!(!band.admits(f32::NAN, false) && !band.admits(f32::NAN, true));
    }
    let tiers = Stand::new(vec![tree(1, [0.0; 3])]);
    let frame = TierFrame::from_view(&tiers.ladder.index, None);
    for tier in [FULL, REDUCED, IMPOSTOR] {
        assert!(!frame.cover(tiers.ladder.tiers[tier][0], true).admitted);
    }
    assert_eq!(impostor_role(None, true, true), None);
    // A bare matrix recovers its eye: the same size as the declared one.
    let px = projected_height_px(m, VIEWPORT_H, [4.0, 2.0, -7.0], 1.0, 1.0);
    let declared = radial
        .projected_px([4.0, 2.0, -7.0], 1.0, 1.0)
        .expect("finite");
    assert!(
        (px - declared).abs() <= declared * 1e-5,
        "{px} vs {declared}"
    );
    // An invalid view stages nothing, even a plant at the eye.
    let stand = Stand::new(vec![tree(1, [0.0, EYE_Y - PARTS[0].1, 0.0])]);
    let mut v = stand.view(Mat4::from_cols_array_2d(&m), eye);
    v.tiers = stand.ladder.frame(None);
    let staged = Track::cold(3, 1).stage(&stand, FULL, v);
    assert!(staged.iter().all(|&(n, _)| n == 0));
}

/// One of the main camera's own Sun cascades, over the same square as [`Layer`].
struct MainLayer(Layer);

impl CasterVolume for MainLayer {
    fn overlaps(&self, bounds: ShadowBounds) -> bool {
        self.0.overlaps(bounds)
    }

    fn lateral_width_m(&self) -> f32 {
        self.0.lateral_width_m()
    }

    fn main_camera_cascade(&self) -> bool {
        true
    }
}

#[test]
fn foliage_radial_canopy_casters_skip_only_main_cascades_their_shadow_cannot_reach() {
    let tree = |x: f32| ShadowBounds::new([x - 2.0, 0.0, -2.0], [x + 2.0, 20.0, 2.0]);
    // Three staged casters in one run; the middle one's shadow misses the camera's receivers.
    let mut casters = vec![
        Caster::new(tree(-6.0), 20.0),
        Caster::new(tree(0.0), 20.0),
        Caster::new(tree(6.0), 20.0),
    ];
    casters[1].receives = false;
    let layer = layer_over(0.0, 0.0, 40.0);
    assert_eq!(
        sun_pass_runs(&casters, 3, false, Some(&layer)),
        vec![0..3],
        "a shared or secondary layer keeps it"
    );
    let main = MainLayer(layer);
    assert_eq!(
        sun_pass_runs(&casters, 3, false, Some(&main)),
        vec![0..1, 2..3],
        "a main cascade skips it"
    );
    // Without a fitted volume every staged caster is drawn, and nothing is unstaged.
    assert_eq!(
        sun_pass_runs(&casters, 3, false, None::<&MainLayer>),
        vec![0..3]
    );
    assert!(Caster::new(tree(0.0), 20.0).with_receivers(None).receives);
}
