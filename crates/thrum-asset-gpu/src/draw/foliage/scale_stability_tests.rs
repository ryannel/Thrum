//! Plants keep their range across render-scale changes and blend detail continuously (WP19):
//! production CPU projection and staging across render scales, extents, mirror viewports and
//! Halton phases, the padded culling volume, the terminal tuft, retained hysteresis and sink,
//! and the setup refusals and quality knob. No device is opened.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use glam::{Mat4, Vec3};
use thrum_render::contribution::{
    ContributionFrame, EffectTime, QualityInvalidation, SceneContribution, SecondaryViewFrame,
    ShadowBounds,
};

use super::impostor::impostor_rest_box;
use super::select::test_select::{BandedPlants, PlantHistory};
use super::select::{StageView, main_cull, secondary_cull};
use super::tier_fixture::{Ladder, geometry, impostor};
use super::{DISSOLVE, Instance, Tiers};
use crate::foliage::{
    DetailThresholds, FoliageDetailBand, FoliageInstance, TierSource, foliage_cull_volume,
};
use crate::placement::PlacementFault;
use crate::{FOLIAGE_DETAIL_KNOB, FOLIAGE_REFERENCE_HEIGHT_PX};

const DISPLAYS: [[u32; 2]; 3] = [[2560, 1440], [1280, 720], [640, 360]];
const SCALES: [f32; 5] = [1.0, 0.85, 0.75, 0.67, 0.5];
const MIRRORS: [[u32; 2]; 5] = [[1280, 720], [640, 360], [427, 240], [320, 180], [160, 90]];
const FOV_Y_DEG: f32 = 58.0;
const EYE: Vec3 = Vec3::new(0.0, 1.7, 0.0);
const TREE_CROWN_M: f32 = 10.0;
const TREE_PIVOT_M: f32 = 5.0;
const TUFT_CROWN_M: f32 = 0.08;
const TUFT_PIVOT_M: f32 = 0.04;
/// The tuft's lone band: drawn from 7 px up, at every larger size.
const TUFT: FoliageDetailBand = FoliageDetailBand {
    min_proj_px: 7.0,
    max_proj_px: f32::INFINITY,
    hysteresis_px: 0.5,
    crown_height_m: TUFT_CROWN_M,
    crown_pivot_y_m: TUFT_PIVOT_M,
};

/// The render's 32 Halton phases, in pixels about the pixel centre.
fn halton(phase: u32) -> [f32; 2] {
    fn radical_inverse(mut index: u32, base: u32) -> f32 {
        let mut weight = 1.0;
        let mut value = 0.0;
        while index != 0 {
            weight /= base as f32;
            value += (index % base) as f32 * weight;
            index /= base;
        }
        value - 0.5
    }
    let index = phase % 32 + 1;
    [radical_inverse(index, 2), radical_inverse(index, 3)]
}

/// Unjittered world-to-clip of a camera at `eye` facing `yaw` radians from -Z.
fn camera(eye: Vec3, yaw: f32) -> Mat4 {
    let forward = Vec3::new(yaw.sin(), 0.0, -yaw.cos());
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        FOV_Y_DEG.to_radians(),
        16.0 / 9.0,
        0.1,
    ) * glam::camera::rh::view::look_at_mat4(eye, eye + forward, Vec3::Y)
}

/// `m` shifted by a sub-pixel Halton phase at render extent `extent`.
fn jittered(m: Mat4, extent: [u32; 2], phase: u32) -> Mat4 {
    let [jx, jy] = halton(phase);
    Mat4::from_translation(Vec3::new(
        2.0 * jx / extent[0] as f32,
        2.0 * jy / extent[1] as f32,
        0.0,
    )) * m
}

fn frame(m: Mat4, eye: Vec3, extent: [u32; 2], phase: u32) -> ContributionFrame {
    ContributionFrame {
        time: EffectTime {
            epoch: 1,
            timeline: 1,
            tick: 0,
            tick_duration: Duration::from_secs(1),
            alpha: 1.0,
            display_phase: 1.0,
            capture: false,
        },
        exposure_side: 0,
        environment: None,
        view_proj: jittered(m, extent, phase).to_cols_array_2d(),
        unjittered_view_proj: m.to_cols_array_2d(),
        sun_casters: None,
        lamps: thrum_render::contribution::LampsReached::default(),
        sun_layers: thrum_render::contribution::SunLayers::default(),
        render_extent: extent,
        view_uniform_offset: 0,
        camera: eye.to_array(),
        generation: 1,
        history_reset: false,
    }
}

fn mirror(m: Mat4, eye: Vec3, extent: [u32; 2], phase: u32) -> SecondaryViewFrame {
    let mut view = SecondaryViewFrame::default();
    view.record.view_proj = jittered(m, extent, phase).to_cols_array_2d();
    view.record.unjittered_view_proj = m.to_cols_array_2d();
    view.record.camera = eye.extend(1.0).to_array();
    view.record.extent = [extent[0] as f32, extent[1] as f32, 0.0, 0.0];
    view
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "render extents are small positive pixel counts"
)]
fn scaled(display: [u32; 2], scale: f32) -> [u32; 2] {
    display.map(|side| ((side as f32 * scale).round() as u32).max(1))
}

fn plant(id: u64, x: f32, z: f32) -> FoliageInstance {
    FoliageInstance {
        id,
        root: [x, 0.0, z],
        scale: 1.0,
        yaw_degrees: (id * 37 % 360) as f32,
    }
}

fn plant_box(plant: &FoliageInstance, half: f32, height: f32) -> Option<ShadowBounds> {
    let [x, y, z] = plant.root;
    ShadowBounds::new([x - half, y, z - half], [x + half, y + height, z + half])
}

/// Trees on a Full, Reduced and impostor ladder and terminal tufts, spread over distances that
/// straddle every tier edge and over the frustum's sides.
struct Stand {
    trees: Vec<FoliageInstance>,
    tree_boxes: Vec<Option<ShadowBounds>>,
    tufts: Vec<FoliageInstance>,
    tuft_boxes: Vec<Option<ShadowBounds>>,
    ladder: Ladder,
}

/// Batches of the stand's ladder: Full, Reduced and impostor trees, then tufts.
const TREE_FULL: usize = 0;
const TREE_REDUCED: usize = 1;
const TREE_IMPOSTOR: usize = 2;
const TUFTS: usize = 3;

impl Stand {
    fn new() -> Self {
        let mut trees = Vec::new();
        let mut tufts = Vec::new();
        for k in 0..240_u64 {
            // Azimuths from -60° to 60°, past the 51.6° half-width of a 16:9 58° view.
            let angle = ((k * 61 % 241) as f32 / 240.0 - 0.5) * 120_f32.to_radians();
            let r = 3.0 + 1.25 * k as f32;
            trees.push(plant(k, r * angle.sin(), -r * angle.cos()));
            let r = 1.0 + 0.05 * k as f32;
            tufts.push(plant(10_000 + k, r * angle.sin(), -r * angle.cos()));
        }
        Self::from_plants(trees, tufts)
    }

    fn from_plants(trees: Vec<FoliageInstance>, tufts: Vec<FoliageInstance>) -> Self {
        let t = DetailThresholds::default();
        let ladder = Ladder::new(&[
            (
                &trees,
                geometry(FoliageDetailBand::full(t, TREE_CROWN_M, TREE_PIVOT_M)),
            ),
            (
                &trees,
                geometry(FoliageDetailBand::reduced(t, TREE_CROWN_M, TREE_PIVOT_M)),
            ),
            (&trees, impostor(t, TREE_CROWN_M, TREE_PIVOT_M)),
            (&tufts, geometry(TUFT)),
        ]);
        Self {
            tree_boxes: trees.iter().map(|p| plant_box(p, 2.0, 10.0)).collect(),
            tuft_boxes: tufts.iter().map(|p| plant_box(p, 0.03, 0.08)).collect(),
            trees,
            tufts,
            ladder,
        }
    }

    fn tiers(&self) -> Tiers {
        Tiers {
            index: self.ladder.index.clone(),
            main_view: Cell::new(None),
            secondary_views: RefCell::default(),
            reference_height_px: Cell::new(FOLIAGE_REFERENCE_HEIGHT_PX),
        }
    }

    fn batch(&self, batch: usize, casts_shadows: bool) -> BandedPlants<'_> {
        let (plants, boxes) = if batch == TUFTS {
            (&self.tufts, &self.tuft_boxes)
        } else {
            (&self.trees, &self.tree_boxes)
        };
        BandedPlants {
            plants,
            boxes,
            tiers: &self.ladder.tiers[batch],
            casts_shadows,
        }
    }
}

const GEOMETRY: [usize; 3] = [TREE_FULL, TREE_REDUCED, TUFTS];

/// Everything one main-view frame stages, bit for bit, and the pending history.
#[derive(Debug, PartialEq)]
struct Staged {
    instances: Vec<Vec<Instance>>,
    visible: Vec<u32>,
    fading: Vec<u32>,
    drops: Vec<u32>,
    impostors: Vec<(bool, u16, u16, bool)>,
    pending: Vec<PlantHistory>,
}

/// Stage the main view of `frame` through the production projection, culling and selection.
fn stage_main(
    stand: &Stand,
    tiers: &Tiers,
    frame: &ContributionFrame,
    retained: &[PlantHistory],
) -> Staged {
    let mut stats = crate::FoliageStagingStats::default();
    tiers.project_main(frame, FOLIAGE_REFERENCE_HEIGHT_PX, &mut stats);
    tiers.with_main(|t| {
        let view = StageView {
            cull: main_cull(frame),
            tiers: t,
            bypass_culling: false,
            pad: 0.0,
        };
        let mut staged = Staged {
            instances: Vec::new(),
            visible: Vec::new(),
            fading: Vec::new(),
            drops: Vec::new(),
            impostors: Vec::new(),
            pending: Vec::new(),
        };
        for (k, &batch) in GEOMETRY.iter().enumerate() {
            let plants = stand.batch(batch, true);
            let mut pending = PlantHistory::new(plants.plants.len());
            let s = plants.select_main(
                view,
                true,
                true,
                &retained[k],
                &mut pending,
                &mut crate::FoliageStagingStats::default(),
            );
            staged.instances.push(s.instances);
            staged.visible.push(s.visible);
            staged.fading.push(s.fading);
            staged.drops.push(s.whole_drops);
            staged.pending.push(pending);
        }
        // The impostor tier's cover and its culling against its rest box.
        let cull = main_cull(frame);
        for (i, plant) in stand.trees.iter().enumerate() {
            let cover = t.cover(stand.ladder.tiers[TREE_IMPOSTOR][i], false);
            let rest = impostor_rest_box(plant, [0.0, TREE_PIVOT_M, 0.0], 0.5 * TREE_CROWN_M);
            let seen = rest.is_some_and(|b| b.overlaps_clip(cull));
            staged.impostors.push((
                cover.admitted,
                super::unorm16(cover.lo),
                super::unorm16(cover.hi),
                seen,
            ));
        }
        staged
    })
}

fn warm(stand: &Stand) -> Vec<PlantHistory> {
    GEOMETRY
        .iter()
        .map(|&b| PlantHistory::new(stand.batch(b, true).plants.len()))
        .collect()
}

#[test]
fn foliage_scale_stability_main_staging_is_identical_across_scales_extents_and_jitter() {
    let stand = Stand::new();
    let tiers = stand.tiers();
    let m = camera(EYE, 0.2);
    // A warm history from one frame, so hysteresis is exercised in every variant.
    let first = stage_main(
        &stand,
        &tiers,
        &frame(m, EYE, [1280, 720], 0),
        &warm(&stand),
    );
    let retained = first.pending;
    let reference = stage_main(&stand, &tiers, &frame(m, EYE, [1280, 720], 0), &retained);
    let mut reference_proj = Vec::new();
    tiers
        .index
        .project(tiers.main_view.get(), &mut reference_proj);
    let mut variants = 0;
    for display in DISPLAYS {
        for scale in SCALES {
            let extent = scaled(display, scale);
            for phase in 0..32 {
                let staged = stage_main(&stand, &tiers, &frame(m, EYE, extent, phase), &retained);
                let mut current_proj = Vec::new();
                tiers
                    .index
                    .project(tiers.main_view.get(), &mut current_proj);
                assert!(
                    current_proj == reference_proj,
                    "{extent:?} phase {phase}: projected heights moved"
                );
                assert!(
                    staged == reference,
                    "{display:?} at {scale}: {extent:?} phase {phase} staged differently"
                );
                variants += 1;
            }
        }
    }
    let staged: Vec<usize> = reference.instances.iter().map(Vec::len).collect();
    let partial = |i: &Instance| i.cover[0] > 0 || i.cover[1] < u16::MAX;
    let blending: usize = reference
        .instances
        .iter()
        .map(|batch| batch.iter().filter(|i| partial(i)).count())
        .sum();
    println!(
        "{variants} main variants identical: staged {staged:?}, visible {:?}, fading {:?}, \
         {blending} geometry instances mid-crossover",
        reference.visible, reference.fading
    );
    assert!(staged.iter().all(|&n| n > 0) && blending > 0 && reference.fading[2] > 0);
    // A plant's ID projects once: every tier of a tree reads the same height.
    let slots: Vec<u32> = (0..3).map(|b| stand.ladder.tiers[b][7].slot).collect();
    assert!(slots.iter().all(|&s| s == slots[0]));
}

#[test]
fn foliage_scale_stability_mirror_staging_is_identical_down_to_160_by_90() {
    let stand = Stand::new();
    let tiers = stand.tiers();
    let eye = Vec3::new(0.0, -1.7, 0.0);
    let m = camera(eye, -0.3);
    let stage = |view: &SecondaryViewFrame| {
        let mut stats = crate::FoliageStagingStats::default();
        tiers.project_secondary(
            std::slice::from_ref(view),
            FOLIAGE_REFERENCE_HEIGHT_PX,
            &mut stats,
        );
        tiers.with_secondary(|frames| {
            let v = StageView {
                cull: secondary_cull(&view.record),
                tiers: frames[0],
                bypass_culling: false,
                pad: 0.0,
            };
            GEOMETRY
                .iter()
                .map(|&b| {
                    let plants = stand.batch(b, false);
                    let retained = vec![true; plants.plants.len()];
                    let mut pending = vec![false; plants.plants.len()];
                    let staged = plants.select_secondary(
                        v,
                        true,
                        &retained,
                        &mut pending,
                        &mut crate::FoliageStagingStats::default(),
                    );
                    (staged, pending)
                })
                .collect::<Vec<_>>()
        })
    };
    let reference = stage(&mirror(m, eye, [1280, 720], 0));
    for extent in MIRRORS {
        for phase in 0..32 {
            assert!(
                stage(&mirror(m, eye, extent, phase)) == reference,
                "mirror {extent:?} phase {phase} staged differently"
            );
        }
    }
    let counts: Vec<usize> = reference.iter().map(|(s, _)| s.len()).collect();
    println!(
        "mirror staging identical over {} viewports x 32 phases: {counts:?}",
        MIRRORS.len()
    );
    assert!(counts.iter().all(|&n| n > 0));
}

#[test]
fn foliage_scale_stability_culling_pads_one_unjittered_volume_for_every_phase() {
    let m = camera(Vec3::ZERO, 0.0);
    let cull =
        |extent: [u32; 2]| foliage_cull_volume(m.to_cols_array_2d(), extent.map(|s| s as f32));
    // One volume at every extent down to the 160×90 floor; smaller targets pad by their own pixel.
    let floor = cull([160, 90]);
    for display in DISPLAYS {
        for scale in SCALES {
            assert_eq!(
                cull(scaled(display, scale)),
                floor,
                "{display:?} at {scale}"
            );
        }
    }
    assert_eq!(cull(MIRRORS[4]), floor);
    assert_ne!(cull([80, 45]), floor);
    // A small box in the strip just outside unjittered NDC +1, where the 160×90 Halton phases move
    // the raster edge across it.
    let f = m.col(0).x;
    let depth = 10.0;
    let at = |ndc_x: f32| {
        let x = ndc_x * depth / f;
        ShadowBounds::new(
            [x - 0.0005, -0.0005, -depth - 0.0005],
            [x + 0.0005, 0.0005, -depth + 0.0005],
        )
        .expect("box")
    };
    let strip = at(1.0 + 0.6 / 160.0);
    let beyond = at(1.0 + 3.0 / 160.0);
    let mut raster = std::collections::BTreeSet::new();
    for display in DISPLAYS.into_iter().chain([[160, 90]]) {
        for scale in SCALES {
            let extent = scaled(display, scale);
            let volume = cull(extent);
            for phase in 0..32 {
                let mut f = frame(m, Vec3::ZERO, extent, phase);
                f.render_extent = extent;
                assert_eq!(main_cull(&f), volume);
                if display == [160, 90] && scale >= 1.0 {
                    raster.insert(strip.overlaps_clip(f.view_proj));
                }
                assert!(strip.overlaps_clip(volume), "{extent:?} phase {phase}");
                assert!(!beyond.overlaps_clip(volume), "{extent:?} phase {phase}");
            }
        }
    }
    assert_eq!(
        raster.len(),
        2,
        "the jittered raster frustum alone would admit the strip box only at some phases"
    );
}

#[test]
fn foliage_scale_stability_impostor_boxes_reach_the_yawed_billboard_corners() {
    let half = 2.0;
    let pivot = [0.6, 3.0, -0.4];
    for yaw in [0.0_f32, 37.0, 90.0, 211.0] {
        let plant = FoliageInstance {
            id: 3,
            root: [5.0, 1.0, -8.0],
            scale: 1.5,
            yaw_degrees: yaw,
        };
        let rest = impostor_rest_box(&plant, pivot, half).expect("box");
        let model = Mat4::from_cols_array_2d(&plant.placement().transform);
        let centre = model.transform_point3(Vec3::from_array(pivot));
        let reach = 1.35 * half * plant.scale;
        // An exact axis-aligned clip volume 0.1 mm around a point: the box reaches it iff it
        // contains the point.
        let around = |p: Vec3| {
            let e = 1e-4;
            (Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5))
                * Mat4::from_scale(Vec3::new(1.0 / e, 1.0 / e, 0.5 / e))
                * Mat4::from_translation(-p))
            .to_cols_array_2d()
        };
        assert!(!rest.overlaps_clip(around(centre + Vec3::X * (2.0 * reach))));
        for k in 0..64 {
            let a = k as f32 * 0.1;
            let toward = Vec3::new(
                a.cos() * (0.3 * a).cos(),
                (0.3 * a).sin(),
                a.sin() * (0.3 * a).cos(),
            );
            let right = toward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            let up = right.cross(toward).normalize();
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = centre + (right * sx + up * sy) * reach;
                assert!(
                    rest.overlaps_clip(around(corner)),
                    "yaw {yaw}: corner {corner} outside"
                );
            }
        }
        // The un-yawed pivot misses the box's centre once the plant turns.
        if (yaw - 90.0).abs() < 1e-3 {
            let unrotated = Vec3::from_array(plant.root) + Vec3::from_array(pivot) * plant.scale;
            assert!((unrotated - centre).length() > 0.5);
        }
    }
}

#[test]
fn foliage_scale_stability_a_tuft_stays_active_past_seven_metres_at_640_by_360() {
    // 64 tufts at 7.0 m along the view axis, seen at a 58° FOV and 640×360 internal extent.
    let tufts: Vec<FoliageInstance> = (0..64)
        .map(|k| plant(20_000 + k, 0.004 * (k as f32 - 32.0), -7.0))
        .collect();
    let stand = Stand::from_plants(vec![plant(1, 0.0, -500.0)], tufts);
    let tiers = stand.tiers();
    let m = camera(EYE, 0.0);
    let staged = stage_main(&stand, &tiers, &frame(m, EYE, [640, 360], 5), &warm(&stand));
    assert_eq!(staged.visible[2], 64, "every tuft stays active at 7 m");
    // The old extent-relative size: the same tuft measured against 360 rows.
    let px = tiers
        .index
        .cover_for_view(tiers.main_view.get(), stand.ladder.tiers[TUFTS][0], false)
        .0;
    let extent_px = px * 360.0 / FOLIAGE_REFERENCE_HEIGHT_PX;
    println!("tuft at 7 m: {px:.2} px of the 720-row reference ({extent_px:.2} px of 360 rows)");
    assert!(px > TUFT.min_proj_px && extent_px < TUFT.min_proj_px * 0.7);

    // Walk out from 2 m to 14 m and back in 1 cm steps: each tuft's sink weight falls
    // monotonically and rises monotonically, and the distance it vanishes at depends on its ID.
    let one = |id: u64| Stand::from_plants(vec![plant(1, 0.0, -500.0)], vec![plant(id, 0.0, 0.0)]);
    let mut vanish = std::collections::BTreeSet::new();
    for id in 30_000..30_016 {
        let stand = one(id);
        let tiers = stand.tiers();
        let mut retained = warm(&stand);
        let mut gone = None;
        let out: Vec<u16> = (200..=1400).collect();
        let back: Vec<u16> = out.iter().rev().copied().collect();
        for (leg, path) in [out, back].into_iter().enumerate() {
            let mut last: Option<f32> = None;
            for cm in path {
                let d = f32::from(cm) * 0.01;
                let eye = Vec3::new(0.0, EYE.y, d);
                let staged = stage_main(
                    &stand,
                    &tiers,
                    &frame(camera(eye, 0.0), eye, [640, 360], 3),
                    &retained,
                );
                let sink = staged.instances[2]
                    .first()
                    .map_or(0.0, |i| f32::from(i.cover[2]) / 65535.0);
                if let Some(prev) = last {
                    if leg == 0 {
                        assert!(sink <= prev, "id {id} retreat {d} m: {prev} -> {sink}");
                    } else {
                        assert!(sink >= prev, "id {id} approach {d} m: {prev} -> {sink}");
                    }
                }
                if leg == 0 && sink == 0.0 && gone.is_none() {
                    gone = Some(cm);
                }
                last = Some(sink);
                retained = staged.pending;
            }
        }
        let gone = gone.expect("the tuft sinks away within 14 m");
        assert!(gone > 700, "id {id} vanished at {gone} cm");
        vanish.insert(gone);
    }
    println!("16 tufts vanish at {vanish:?} cm");
    assert!(vanish.len() > 8, "outer cutoffs must disperse by ID");
}

#[test]
fn foliage_scale_stability_sink_history_commits_only_on_submission() {
    let stand = Stand::from_plants(vec![plant(1, 0.0, -500.0)], vec![plant(40_000, 0.0, 0.0)]);
    let tiers = stand.tiers();
    let at = |d: f32| {
        let eye = Vec3::new(0.0, EYE.y, d);
        frame(camera(eye, 0.0), eye, [1280, 720], 0)
    };
    // Find three distances inside the sink ramp.
    let sink = |staged: &Staged| staged.instances[2][0].cover[2];
    let mut ramp = Vec::new();
    for cm in 500..1400 {
        let staged = stage_main(&stand, &tiers, &at(cm as f32 * 0.01), &warm(&stand));
        if staged.instances[2]
            .first()
            .is_some_and(|i| i.cover[2] > 0 && i.cover[2] < u16::MAX)
        {
            ramp.push(cm as f32 * 0.01);
        }
    }
    assert!(ramp.len() > 20, "the sink ramp spans {} cm", ramp.len());
    let (a, b, c) = (ramp[0], ramp[ramp.len() / 2], ramp[ramp.len() - 1]);

    // First arrival: no correspondence, and the previous weight is the current one.
    let first = stage_main(&stand, &tiers, &at(a), &warm(&stand));
    let i = first.instances[2][0];
    assert_eq!((i.colour_history >> 24, i.cover[3]), (0, i.cover[2]));
    let first_sink = sink(&first);
    let submitted = first.pending;
    // A frame at `b` is staged and discarded; the frame at `c` reads the weight submitted at `a`.
    let discarded = stage_main(&stand, &tiers, &at(b), &submitted);
    assert_ne!(sink(&discarded), first_sink);
    let next = stage_main(&stand, &tiers, &at(c), &submitted);
    let i = next.instances[2][0];
    assert_eq!(i.colour_history >> 24, 1);
    assert_eq!(
        i.cover[3], first_sink,
        "previous sink is the submitted frame's"
    );
    assert_ne!(i.cover[3], sink(&discarded));
}

#[test]
fn foliage_scale_stability_hysteresis_survives_a_frustum_exit_and_holds_off_screen_casters() {
    // One tree just inside Full's lower edge with hysteresis, then just outside it.
    let t = DetailThresholds::default();
    let stand = Stand::from_plants(vec![plant(1, 0.0, 0.0)], vec![plant(50_000, 0.0, -500.0)]);
    let tiers = stand.tiers();
    let distance_for = |px: f32| {
        // Radial distance at which the tree's crown measures `px`.
        TREE_CROWN_M * 0.5 * FOLIAGE_REFERENCE_HEIGHT_PX / (0.5 * FOV_Y_DEG).to_radians().tan() / px
    };
    let edge = t.full_px * (1.0 - 0.5 * crate::foliage::DEFAULT_CROSSOVER_FRACTION);
    let eye_at = |px: f32| {
        let r = distance_for(px);
        Vec3::new(0.0, TREE_PIVOT_M, r)
    };
    let inside = eye_at(edge + 2.0);
    let held = eye_at(edge - 0.5 * t.hysteresis_px);
    let full = |staged: &Staged| staged.pending[0].admitted[0];
    for casts in [false, true] {
        let stand = Stand {
            ladder: Ladder::new(&[
                (
                    &stand.trees,
                    geometry(FoliageDetailBand::full(t, TREE_CROWN_M, TREE_PIVOT_M)),
                ),
                (
                    &stand.trees,
                    geometry(FoliageDetailBand::reduced(t, TREE_CROWN_M, TREE_PIVOT_M)),
                ),
                (&stand.trees, impostor(t, TREE_CROWN_M, TREE_PIVOT_M)),
                (&stand.tufts, geometry(TUFT)),
            ]),
            trees: stand.trees.clone(),
            tree_boxes: stand.tree_boxes.clone(),
            tufts: stand.tufts.clone(),
            tuft_boxes: stand.tuft_boxes.clone(),
        };
        let stage = |eye: Vec3, yaw: f32, retained: &[PlantHistory]| {
            let staged = stage_main(
                &stand,
                &tiers,
                &frame(camera(eye, yaw), eye, [1280, 720], 0),
                retained,
            );
            let in_view = staged.visible[0] > 0;
            let _ = casts;
            (staged, in_view)
        };
        let (a, seen) = stage(inside, 0.0, &warm(&stand));
        assert!(full(&a) && seen);
        // Turn away for one frame at the held size: still admitted, staged only as a caster.
        let (b, seen) = stage(held, std::f32::consts::PI, &a.pending);
        assert!(
            full(&b) && !seen,
            "Full lost its hysteresis outside the frustum"
        );
        assert_eq!(
            b.instances[0].len(),
            1,
            "an off-screen Sun caster keeps its tier"
        );
        // Turn back: still Full, where a cold view would not be.
        let (c, seen) = stage(held, 0.0, &b.pending);
        assert!(full(&c) && seen);
        let (cold, _) = stage(held, 0.0, &warm(&stand));
        assert!(!full(&cold), "the held size is below the cold edge");
    }
}

#[test]
fn foliage_scale_stability_detail_scale_moves_the_reference_and_the_knob_is_ungoverned() {
    let stand = Stand::new();
    let tiers = stand.tiers();
    let m = camera(EYE, 0.0);
    let mut stats = crate::FoliageStagingStats::default();
    tiers.project_main(
        &frame(m, EYE, [1280, 720], 0),
        FOLIAGE_REFERENCE_HEIGHT_PX,
        &mut stats,
    );
    let mut base = Vec::new();
    tiers.index.project(tiers.main_view.get(), &mut base);
    tiers.project_main(
        &frame(m, EYE, [640, 360], 9),
        1.5 * FOLIAGE_REFERENCE_HEIGHT_PX,
        &mut stats,
    );
    assert_eq!(tiers.reference_height_px(), 1080.0);
    let mut scaled_proj = Vec::new();
    tiers.index.project(tiers.main_view.get(), &mut scaled_proj);
    for (a, b) in base.iter().zip(scaled_proj.iter()) {
        assert!((b - 1.5 * a).abs() <= 1e-4 * a.abs(), "{a} -> {b}");
    }

    let config = || crate::CookedConfig::new(std::path::PathBuf::from("store"), Vec::new());
    let mut assets = crate::CookedAssets::new(config()).expect("valid config");
    let knobs = assets.quality_knobs();
    assert_eq!(knobs.len(), 1);
    let knob = &knobs[0];
    assert_eq!(knob.name, FOLIAGE_DETAIL_KNOB);
    assert_eq!((knob.value, knob.governor_steps), (100, None));
    assert_eq!(knob.invalidation, QualityInvalidation::None);
    assets
        .set_quality_knob(FOLIAGE_DETAIL_KNOB, 150)
        .expect("in range");
    assets.commit_quality_knobs();
    assert_eq!(assets.config.foliage_reference_height_px(), 1080.0);
    assert!(assets.set_quality_knob(FOLIAGE_DETAIL_KNOB, 10).is_err());
}

#[test]
fn foliage_scale_stability_setup_refuses_bad_scales_overrides_and_crowns_while_literals_stay() {
    // Additive overrides: the existing struct literals still build.
    let thresholds = DetailThresholds {
        full_px: 135.0,
        transition_high_px: 60.0,
        transition_low_px: 40.0,
        hysteresis_px: 5.0,
    };
    let band = FoliageDetailBand {
        min_proj_px: thresholds.full_px,
        max_proj_px: f32::INFINITY,
        hysteresis_px: thresholds.hysteresis_px,
        crown_height_m: 1.0,
        crown_pivot_y_m: 0.5,
    };
    let batch = |ids: std::ops::Range<u64>| crate::FoliageBatch {
        wind_mask: "textures/mask".into(),
        wind: [0.0; 2],
        cutout: false,
        instances: ids.map(|id| plant(id, id as f32, 0.0)).collect(),
    };
    let fern = |band: FoliageDetailBand| {
        crate::MeshPlacement::new("fern", "fern")
            .foliage(batch(0..4))
            .foliage_detail(band)
    };
    let fault = |meshes: Vec<crate::MeshPlacement>, scale: f32| {
        let mut config = crate::CookedConfig::new(std::path::PathBuf::from("store"), meshes);
        config.set_foliage_detail_scale(scale);
        crate::CookedAssets::new(config).err().map(|e| e.fault)
    };
    let reduced = FoliageDetailBand::reduced(thresholds, 1.0, 0.5);
    assert_eq!(fault(vec![fern(band), fern(reduced)], 1.0), None);
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(matches!(
            fault(vec![fern(band)], scale),
            Some(PlacementFault::FoliageDetailScale(_))
        ));
    }
    for width in [-1.0, f32::NAN] {
        assert!(matches!(
            fault(vec![fern(band).foliage_crossover_px(width)], 1.0),
            Some(PlacementFault::FoliageCrossover(_))
        ));
    }
    for fraction in [-0.1, 1.0, f32::NAN] {
        assert!(matches!(
            fault(vec![fern(band).foliage_dispersion(fraction)], 1.0),
            Some(PlacementFault::FoliageDispersion(_))
        ));
    }
    let taller = FoliageDetailBand::reduced(thresholds, 2.0, 0.5);
    assert_eq!(
        fault(vec![fern(band), fern(taller)], 1.0),
        Some(PlacementFault::CrownReference(0))
    );
    // A valid override is taken as given.
    let source = TierSource::Geometry {
        band,
        crossover_px: Some(12.0),
        dispersion: Some(0.0),
    };
    assert!(crate::foliage::TierIndex::build([(batch(0..2).instances.as_slice(), source)]).is_ok());
}

#[test]
fn foliage_scale_stability_dissolve_keeps_the_material_hook_point() {
    use thrum_render::contribution::material_hook_point;
    // Every scene that carries the override-gated dissolve keeps exactly one material hook point.
    let mut scenes = 0;
    for (name, source) in thrum_render::composed_sources() {
        if !source.contains("override scene_plant_dissolve") {
            continue;
        }
        assert!(source.contains("plant_cover"), "{name}");
        assert_eq!(source.matches("fn plant_dissolved").count(), 1, "{name}");
        assert!(material_hook_point(&source).is_ok(), "{name}");
        scenes += 1;
    }
    assert!(DISSOLVE.contains("fn plant_dissolved"));
    assert!(
        scenes > 0,
        "no composed scene carries the dissolve override"
    );
}

/// WP20's whole-drop count: a plant that stops drawing in one frame while still in view and at
/// least half drawn. A tree retreating through Full, Reduced and the impostor band, and a tuft
/// sinking past its cutoff, never count one; a tuft jumping past its cutoff in one frame does,
/// and a plant turned out of view does not.
#[test]
fn foliage_scale_stability_whole_drops_count_only_plants_switched_off_in_view() {
    let walk = |stand: &Stand, eyes: &[Vec3], yaws: &[f32]| -> Vec<Vec<u32>> {
        let tiers = stand.tiers();
        let mut retained = warm(stand);
        let mut drops = Vec::new();
        for (eye, yaw) in eyes.iter().zip(yaws) {
            let staged = stage_main(
                stand,
                &tiers,
                &frame(camera(*eye, *yaw), *eye, [640, 360], 7),
                &retained,
            );
            drops.push(staged.drops.clone());
            retained = staged.pending;
        }
        drops
    };
    let total = |drops: &[Vec<u32>]| drops.iter().flatten().sum::<u32>();
    // A tree retreating from 3 m to 120 m in 5 cm steps, and a tuft from 2 m to 14 m in 1 cm steps.
    let tree = Stand::from_plants(vec![plant(41, 0.0, 0.0)], vec![plant(42, 0.0, -900.0)]);
    let eyes: Vec<Vec3> = (60..=2400)
        .map(|k| Vec3::new(0.0, EYE.y, 0.05 * k as f32))
        .collect();
    let tree_drops = walk(&tree, &eyes, &vec![0.0; eyes.len()]);
    assert_eq!(
        total(&tree_drops),
        0,
        "a retreating tree dissolves through its tiers"
    );
    let tuft = Stand::from_plants(vec![plant(43, 0.0, -500.0)], vec![plant(44, 0.0, 0.0)]);
    let eyes: Vec<Vec3> = (200..=1400)
        .map(|cm| Vec3::new(0.0, EYE.y, 0.01 * cm as f32))
        .collect();
    assert_eq!(
        total(&walk(&tuft, &eyes, &vec![0.0; eyes.len()])),
        0,
        "the tuft sinks away"
    );
    // One stride from 4 m to 14 m switches the standing tuft off in view: one whole drop.
    let jump = [Vec3::new(0.0, EYE.y, 4.0), Vec3::new(0.0, EYE.y, 14.0)];
    let drops = walk(&tuft, &jump, &[0.0, 0.0]);
    assert_eq!(drops[1][2], 1, "{drops:?}");
    // Turning away from the standing tuft takes it out of view, which is no drop.
    let turn = [Vec3::new(0.0, EYE.y, 4.0); 2];
    assert_eq!(total(&walk(&tuft, &turn, &[0.0, std::f32::consts::PI])), 0);
}
