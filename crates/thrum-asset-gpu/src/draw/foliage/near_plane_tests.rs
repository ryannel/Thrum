//! Walking past a plant: production CPU staging around the near guard, for the main view, a
//! reflected view and the Sun passes, on one generated still plant. No device is opened.

use glam::{Mat4, Vec3, Vec4};
use thrum_render::contribution::ShadowBounds;

use super::Instance;
use super::select::test_select::{BandedPlants, PlantHistory};
use super::select::{CasterVolume, StageView, sun_pass_runs, view_shadow_count};
use super::tier_fixture::{Ladder, geometry, impostor};
use crate::foliage::{
    DetailThresholds, FoliageDetailBand, FoliageInstance, RadialView, foliage_cull_volume,
    plant_phase, wind_displacement_bound,
};

const NEAR_M: f32 = 0.05;
const VIEWPORT_H: f32 = 720.0;
const CROWN_M: f32 = 0.4;
const PIVOT_Y_M: f32 = 1.0;
/// Eye height of the walking camera, a little above the plant's pivot.
const EYE_Y: f32 = 1.04;
/// Pivot depths of the walk, then a pose past the whole bound.
const WALK: [f32; 5] = [0.07, 0.05, 0.005, 0.0, -0.06];
const EXIT: f32 = -0.40;
/// Reflection plane of the mirror slot.
const MIRROR_Y: f32 = 2.0;

/// The generated plant mesh: a stem reaching 0.30 m forward of the pivot, then two leaves
/// near its tip. Each primitive is one triangle; local origin is the root.
const POSITIONS: [[f32; 3]; 9] = [
    [-0.008, 1.0, 0.0],
    [0.008, 1.0, 0.0],
    [0.0, 1.02, -0.30],
    [0.0, 1.0, -0.27],
    [0.06, 1.0, -0.27],
    [0.03, 1.08, -0.27],
    [0.0, 1.0, -0.27],
    [-0.06, 1.0, -0.27],
    [-0.03, 1.08, -0.27],
];
const INDEX_COUNT: u32 = 9;
const TRIANGLES: u64 = INDEX_COUNT as u64 / 3;
/// One interior point on each primitive: stem, right leaf, left leaf.
const INTERIOR: [[f32; 3]; 3] = [
    [0.0, 1.01, -0.20],
    [0.03, 1.027, -0.27],
    [-0.03, 1.027, -0.27],
];
const INSTANCE_BYTES: usize = size_of::<Instance>();

fn plant(id: u64, root: [f32; 3]) -> FoliageInstance {
    FoliageInstance {
        id,
        root,
        scale: 1.0,
        yaw_degrees: 0.0,
    }
}

fn mesh_box(plant: &FoliageInstance) -> Option<ShadowBounds> {
    let (min, max) = POSITIONS.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))),
    );
    crate::draw::world_caster_bounds(
        Mat4::from_cols_array_2d(&plant.placement().transform),
        min,
        max,
    )
}

fn full() -> FoliageDetailBand {
    FoliageDetailBand::full(DetailThresholds::default(), CROWN_M, PIVOT_Y_M)
}

fn reduced() -> FoliageDetailBand {
    FoliageDetailBand::reduced(DetailThresholds::default(), CROWN_M, PIVOT_Y_M)
}

fn projection() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60_f32.to_radians(),
        16.0 / 9.0,
        NEAR_M,
    )
}

/// Main camera looking along -Z with the plant's pivot at `depth` in front.
fn main_view(depth: f32) -> Mat4 {
    let eye = Vec3::new(0.0, EYE_Y, depth);
    projection() * glam::camera::rh::view::look_at_mat4(eye, eye - Vec3::Z, Vec3::Y)
}

/// A mirror slot reflecting the world across `y = MIRROR_Y`, its eye looking along -Z with the
/// reflected pivot at `depth` in front.
fn reflected_view(depth: f32) -> Mat4 {
    let reflect = Mat4::from_cols(
        Vec4::X,
        -Vec4::Y,
        Vec4::Z,
        Vec4::new(0.0, 2.0 * MIRROR_Y, 0.0, 1.0),
    );
    let eye = Vec3::new(0.0, 2.0 * MIRROR_Y - EYE_Y, depth);
    projection() * glam::camera::rh::view::look_at_mat4(eye, eye - Vec3::Z, Vec3::Y) * reflect
}

/// Independent check that a world point is inside the side planes and in front of the near plane.
fn inside_clip(m: Mat4, p: [f32; 3]) -> bool {
    let c = m * Vec3::from(p).extend(1.0);
    c.w >= NEAR_M && c.x.abs() <= c.w && c.y.abs() <= c.w && c.z >= 0.0 && c.z <= c.w
}

/// The stand's plants, drawn by a Full, a Reduced and an impostor batch, as one ladder.
struct Stand {
    plants: Vec<FoliageInstance>,
    boxes: Vec<Option<ShadowBounds>>,
    ladder: Ladder,
}

impl Stand {
    fn new(plants: Vec<FoliageInstance>) -> Self {
        let boxes = plants.iter().map(mesh_box).collect();
        let ladder = Ladder::new(&[
            (&plants, geometry(full())),
            (&plants, geometry(reduced())),
            (
                &plants,
                impostor(DetailThresholds::default(), CROWN_M, PIVOT_Y_M),
            ),
        ]);
        Self {
            plants,
            boxes,
            ladder,
        }
    }

    fn batch(&self, band: FoliageDetailBand, casts_shadows: bool) -> BandedPlants<'_> {
        BandedPlants {
            plants: &self.plants,
            boxes: &self.boxes,
            tiers: &self.ladder.tiers[usize::from(band != full())],
            casts_shadows,
        }
    }

    /// One view of the stand at the 720-pixel reference height.
    fn view(&self, m: Mat4, bypass_culling: bool) -> StageView<'_> {
        StageView {
            cull: foliage_cull_volume(m.to_cols_array_2d(), [1280.0, 720.0]),
            tiers: self
                .ladder
                .frame(RadialView::from_view_proj(m.to_cols_array_2d(), VIEWPORT_H)),
            bypass_culling,
            pad: wind_displacement_bound([0.0, 0.0]),
        }
    }

    /// Impostor admission for plant `i`, as the impostor batch staging decides it.
    fn impostor_draws(&self, m: Mat4, i: usize, was_active: bool) -> bool {
        self.view(m, true)
            .tiers
            .cover(self.ladder.tiers[2][i], was_active)
            .admitted
    }

    fn cell(&self, pad: f32) -> Option<ShadowBounds> {
        self.boxes
            .iter()
            .flatten()
            .copied()
            .reduce(ShadowBounds::union)
            .and_then(|b| b.expanded([pad, 0.0, pad]))
    }
}

/// Retained per-view selection, advanced the way `submitted` advances it. A secondary view
/// admits only what it draws, so it keeps `admitted` alone.
struct Track {
    retained: PlantHistory,
}

impl Track {
    fn cold(n: usize) -> Self {
        Self {
            retained: PlantHistory::new(n),
        }
    }

    fn warm(n: usize) -> Self {
        Self {
            retained: PlantHistory {
                admitted: vec![true; n],
                drawn: vec![true; n],
                sink: vec![1.0; n],
                share: vec![1.0; n],
            },
        }
    }

    fn main(
        &mut self,
        plants: BandedPlants<'_>,
        v: StageView<'_>,
        cell: Option<ShadowBounds>,
    ) -> (Vec<Instance>, u32) {
        let mut pending = PlantHistory::new(self.retained.admitted.len());
        let s = plants.select_main(
            v,
            v.sees_cell(cell),
            true,
            &self.retained,
            &mut pending,
            &mut crate::FoliageStagingStats::default(),
        );
        self.retained = pending;
        (s.instances, s.visible)
    }

    fn secondary(
        &mut self,
        plants: BandedPlants<'_>,
        v: StageView<'_>,
        cell: Option<ShadowBounds>,
    ) -> Vec<Instance> {
        let mut pending = vec![false; self.retained.admitted.len()];
        let s = plants.select_secondary(
            v,
            v.sees_cell(cell),
            &self.retained.admitted,
            &mut pending,
            &mut crate::FoliageStagingStats::default(),
        );
        self.retained.admitted = pending;
        s
    }
}

fn assert_is(instance: &Instance, plant: &FoliageInstance, what: &str) {
    assert_eq!(
        instance.model,
        plant.placement().transform,
        "{what}: transform"
    );
    assert_eq!(
        instance.phase.to_bits(),
        plant_phase(plant.id).to_bits(),
        "{what}: identity"
    );
}

/// One walk of a camera past the plant: Full, Reduced and impostor selection in step, and the
/// identical unbanded batch.
fn walk(poses: &[f32], camera: fn(f32) -> Mat4, slot: &str, casts_shadows: bool) {
    let stand = Stand::new(vec![plant(7, [0.0, 0.0, 0.0])]);
    let crossing = stand.plants[0];
    let pad = wind_displacement_bound([0.0, 0.0]);
    let cell = stand.cell(pad);
    let (mut full_track, mut reduced_track) = (Track::cold(1), Track::cold(1));
    let mut impostor_active = false;
    for &depth in poses {
        let m = camera(depth);
        for p in INTERIOR {
            assert!(
                inside_clip(m, p),
                "{slot} pose {depth}: interior {p:?} not in view"
            );
        }
        let v = stand.view(m, false);
        let (full_staged, reduced_staged) = if slot == "main" {
            let (f, fv) = full_track.main(stand.batch(full(), casts_shadows), v, cell);
            let (r, rv) = reduced_track.main(stand.batch(reduced(), casts_shadows), v, cell);
            assert_eq!(
                fv as usize,
                f.len(),
                "{slot} pose {depth}: Full staged a Sun-only copy"
            );
            assert_eq!(
                rv as usize,
                r.len(),
                "{slot} pose {depth}: Reduced staged a Sun-only copy"
            );
            (f, r)
        } else {
            (
                full_track.secondary(stand.batch(full(), casts_shadows), v, cell),
                reduced_track.secondary(stand.batch(reduced(), casts_shadows), v, cell),
            )
        };
        let impostor = stand.impostor_draws(m, 0, impostor_active);
        impostor_active = impostor;
        let staged_range = sun_pass_runs(
            &[],
            u32::try_from(full_staged.len()).unwrap(),
            false,
            None::<&NoVolume>,
        );
        println!(
            "{slot} pivot depth {depth:+.3} m: Full {} instance(s) {} B, indices 0..{INDEX_COUNT} \
             ({} triangles), Reduced {}, impostor {}, unbanded {}",
            full_staged.len(),
            full_staged.len() * INSTANCE_BYTES,
            full_staged.len() as u64 * TRIANGLES,
            reduced_staged.len(),
            u8::from(impostor),
            u8::from(v.sees_cell(cell)),
        );
        assert_eq!(
            full_staged.len(),
            1,
            "{slot} pose {depth}: Full must stage the plant once"
        );
        assert_is(&full_staged[0], &crossing, slot);
        assert_eq!(
            staged_range,
            vec![0..1],
            "{slot} pose {depth}: instance range"
        );
        assert!(
            reduced_staged.is_empty(),
            "{slot} pose {depth}: Reduced duplicates the plant"
        );
        assert!(
            !impostor,
            "{slot} pose {depth}: impostor duplicates the plant"
        );
        assert!(
            v.sees_cell(cell),
            "{slot} pose {depth}: unbanded cell must draw"
        );
    }
    // Past the whole bound the view releases the plant, as does the unbanded cell. A main-view
    // caster, 0.40 m from the eye, stays a Sun-only Full caster by its radial size (WP21).
    let m = camera(EXIT);
    let v = stand.view(m, false);
    let (staged, visible) = if slot == "main" {
        full_track.main(stand.batch(full(), casts_shadows), v, cell)
    } else {
        (
            full_track.secondary(stand.batch(full(), casts_shadows), v, cell),
            0,
        )
    };
    assert_eq!(visible, 0, "{slot}: plant drawn past the whole bound");
    let sun_only = slot == "main" && casts_shadows;
    assert_eq!(
        staged.len(),
        usize::from(sun_only),
        "{slot}: plant kept past the whole bound"
    );
    assert!(
        !full_track.retained.drawn[0] && full_track.retained.admitted[0],
        "{slot}: past the whole bound the plant is not drawn, but its Full admission (by \
         radial size) is retained, so its hysteresis survives the frustum exit (WP19)"
    );
    assert!(
        !v.sees_cell(cell),
        "{slot}: unbanded cell kept past the whole bound"
    );
}

/// Stands in for "no fitted volume" in [`sun_pass_runs`].
struct NoVolume;

impl CasterVolume for NoVolume {
    fn overlaps(&self, _: ShadowBounds) -> bool {
        true
    }

    fn lateral_width_m(&self) -> f32 {
        0.0
    }

    fn main_camera_cascade(&self) -> bool {
        false
    }
}

#[test]
fn foliage_near_plane_walk_keeps_full_geometry_in_main_view() {
    walk(&WALK, main_view, "main", false);
    walk(&WALK, main_view, "main", true);
}

#[test]
fn foliage_near_plane_walk_keeps_full_geometry_in_reflected_view() {
    // The mirror eye walks the other way round, crossing independently of the main eye.
    let mut reversed = WALK;
    reversed.reverse();
    walk(&WALK, reflected_view, "reflected", false);
    walk(&reversed, reflected_view, "reflected", true);
}

#[test]
fn foliage_near_plane_walk_cold_entry_behind_the_pivot() {
    walk(&[-0.06], main_view, "main", true);
    walk(&[-0.06], reflected_view, "reflected", true);
    walk(&[0.0], main_view, "main", false);
}

#[test]
fn foliage_near_plane_walk_rejects_invalid_depth() {
    let stand = Stand::new(vec![plant(7, [0.0, 0.0, 0.0])]);
    for poison in [f32::NAN, f32::INFINITY] {
        let mut m = main_view(0.07).to_cols_array_2d();
        m[3][3] = poison;
        let m = Mat4::from_cols_array_2d(&m);
        for bypass in [false, true] {
            let v = stand.view(m, bypass);
            for band in [full(), reduced()] {
                let main = Track::cold(1).main(stand.batch(band, true), v, None).0;
                assert!(
                    main.is_empty(),
                    "{poison} depth staged main (bypass {bypass})"
                );
                let mut retained = Track::warm(1);
                assert_eq!(retained.main(stand.batch(band, true), v, None).0, []);
                let sec = Track::cold(1).secondary(stand.batch(band, true), v, None);
                assert!(
                    sec.is_empty(),
                    "{poison} depth staged reflected (bypass {bypass})"
                );
            }
            assert!(!stand.impostor_draws(m, 0, false) && !stand.impostor_draws(m, 0, true));
        }
    }
}

#[test]
fn foliage_near_plane_walk_band_edges_keep_hysteresis() {
    // Full and Reduced cross over across the default crossover centred on `full_px` (WP19); each
    // tier enters where its share of coverage starts and holds the hysteresis margin past it.
    let t = DetailThresholds::default();
    let stand = Stand::new(vec![plant(7, [0.0, 0.0, 0.0])]);
    let cot = 1.0 / 30_f32.to_radians().tan();
    let depth_for = |px: f32| CROWN_M * 0.5 * VIEWPORT_H * cot / px;
    let staged = |band, px: f32, was: bool| {
        let v = stand.view(main_view(depth_for(px)), true);
        let mut track = if was { Track::warm(1) } else { Track::cold(1) };
        !track.main(stand.batch(band, false), v, None).0.is_empty()
    };
    let half = 0.5 * crate::foliage::DEFAULT_CROSSOVER_FRACTION * t.full_px;
    let (start, end) = (t.full_px - half, t.full_px + half);
    // Full enters at the crossover's start and holds down to the hysteresis margin.
    assert!(!staged(full(), start - 2.0, false));
    assert!(staged(full(), start - 2.0, true));
    assert!(staged(full(), start + 2.0, false));
    assert!(!staged(full(), start - t.hysteresis_px - 1.0, true));
    // Reduced, retained or not, keeps the crossover's end plus hysteresis.
    assert!(staged(reduced(), end - 2.0, false));
    assert!(!staged(reduced(), end + 2.0, false));
    assert!(staged(reduced(), end + 2.0, true));
    assert!(!staged(reduced(), end + t.hysteresis_px + 1.0, true));
}

#[test]
fn foliage_near_plane_walk_without_a_tight_box_uses_the_placement_envelope() {
    let mut stand = Stand::new(vec![plant(7, [0.0, 0.0, 0.0])]);
    stand.boxes = vec![None];
    for bypass in [false, true] {
        let crossing = stand.view(main_view(-0.06), bypass);
        assert_eq!(
            Track::cold(1)
                .main(stand.batch(full(), false), crossing, None)
                .0
                .len(),
            1
        );
        let behind = stand.view(main_view(3.0), bypass);
        assert_eq!(
            Track::cold(1)
                .main(stand.batch(full(), true), behind, None)
                .0,
            []
        );
    }
}

/// An orthographic Sun layer looking straight down over a square of `width` metres.
struct Layer(Mat4);

impl Layer {
    fn over(x: f32, z: f32, width: f32) -> Self {
        let h = width * 0.5;
        let eye = Vec3::new(x, 50.0, z);
        let view = glam::camera::rh::view::look_at_mat4(eye, eye - Vec3::Y, Vec3::NEG_Z);
        Self(glam::camera::rh::proj::directx::orthographic(-h, h, -h, h, 0.0, 100.0) * view)
    }
}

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

/// The crossing plant among Sun-only neighbours that must never gain Full geometry from the
/// guard. Every neighbour but the off-screen caster sits outside the Full radial distance.
fn mixed_cell(with_crossing: bool) -> Stand {
    let mut plants = Vec::new();
    if with_crossing {
        plants.push(plant(1, [0.0, 0.0, 0.0]));
    }
    plants.extend([
        // Wholly behind the eye.
        plant(2, [0.0, 0.0, 6.0]),
        plant(3, [-1.0, 0.0, 8.0]),
        plant(4, [2.0, 0.0, 10.0]),
        // Side-plane miss at guard depth.
        plant(5, [-5.0, 0.0, -0.02]),
        // Lateral Sun-only sentinel at guard depth.
        plant(6, [7.0, 0.0, 0.0]),
        // Positive-depth caster below the view, inside the light volume, Full by size.
        plant(8, [0.0, -1.0, -1.0]),
    ]);
    Stand::new(plants)
}

fn triangles(runs: &[std::ops::Range<u32>]) -> u64 {
    runs.iter().map(|r| u64::from(r.end - r.start)).sum::<u64>() * TRIANGLES
}

#[test]
fn foliage_near_plane_casters_add_only_the_restored_plant() {
    let with = mixed_cell(true);
    let without = mixed_cell(false);
    let pad = wind_displacement_bound([0.0, 0.0]);
    let fine = Layer::over(0.0, 0.0, 2.0);
    let missed = Layer::over(20.0, 20.0, 2.0);
    let coarse = Layer::over(0.0, 0.0, 40.0);
    assert!(
        super::geometry_casts(CROWN_M, &fine) && !super::geometry_casts(CROWN_M, &coarse),
        "fixture layers must straddle the geometry caster size"
    );
    let depth = -0.06;
    for bypass in [false, true] {
        let pick = |stand: &Stand| {
            let v = stand.view(main_view(depth), bypass);
            let mut pending = PlantHistory::new(stand.plants.len());
            stand.batch(full(), true).select_main(
                v,
                v.sees_cell(stand.cell(pad)),
                false,
                &PlantHistory::new(stand.plants.len()),
                &mut pending,
                &mut crate::FoliageStagingStats::default(),
            )
        };
        let (a, b) = (pick(&with), pick(&without));
        // Exactly one extra staged instance and caster box: the crossing plant, in view.
        assert_eq!(a.instances.len(), b.instances.len() + 1, "bypass {bypass}");
        assert_eq!(a.visible, b.visible + 1, "bypass {bypass}");
        assert_is(&a.instances[0], &with.plants[0], "restored caster");
        let restored_box = a.casters[0].bounds.expect("restored box");
        let expected_box = with.boxes[0]
            .and_then(|x| x.expanded([pad, 0.0, pad]))
            .unwrap();
        assert_eq!(
            (
                restored_box.overlaps_clip(fine.0.to_cols_array_2d()),
                a.casters[0].crown_m
            ),
            (
                expected_box.overlaps_clip(fine.0.to_cols_array_2d()),
                CROWN_M
            )
        );
        for (x, y) in a.instances[1..].iter().zip(&b.instances) {
            assert_eq!(
                x.model, y.model,
                "neighbour staging changed (bypass {bypass})"
            );
        }
        // Only the off-screen positive-depth caster stays among the neighbours.
        assert_eq!(
            b.instances.len(),
            1,
            "a guard neighbour gained Full (bypass {bypass})"
        );
        assert_is(&b.instances[0], &without.plants[5], "off-screen caster");
        assert_eq!(
            b.visible,
            u32::from(bypass),
            "off-screen caster is Sun-only unless bypassed"
        );

        let count =
            |s: &super::select::test_select::MainSelection, layer: &Layer, coarse_by_impostor| {
                triangles(&sun_pass_runs(
                    &s.casters,
                    u32::try_from(s.instances.len()).unwrap(),
                    coarse_by_impostor,
                    Some(layer),
                ))
            };
        let delta = |layer: &Layer, paired| count(&a, layer, paired) - count(&b, layer, paired);
        assert_eq!(
            delta(&fine, true),
            TRIANGLES,
            "fine layer (bypass {bypass})"
        );
        assert_eq!(delta(&missed, true), 0, "missed layer (bypass {bypass})");
        assert_eq!(
            delta(&coarse, true),
            0,
            "coarse impostor layer (bypass {bypass})"
        );
        assert_eq!(
            delta(&coarse, false),
            TRIANGLES,
            "unpaired coarse layer (bypass {bypass})"
        );
        assert!(
            count(&b, &fine, true) > 0,
            "off-screen caster handoff lost (bypass {bypass})"
        );

        // The reflected slot selects the crossing plant in its own view; its shadow pass draws
        // that selection when the batch volume reaches it.
        let reflect = |stand: &Stand| {
            let rv = stand.view(reflected_view(depth), bypass);
            let cell = stand.cell(pad);
            let selected =
                Track::cold(stand.plants.len()).secondary(stand.batch(full(), true), rv, cell);
            (cell, u32::try_from(selected.len()).unwrap())
        };
        let ((cell_a, sel_a), (cell_b, sel_b)) = (reflect(&with), reflect(&without));
        // With culling bypassed the off-screen neighbour also draws in the mirror by its size.
        let neighbours = u32::from(bypass);
        assert_eq!(
            (sel_a, sel_b),
            (1 + neighbours, neighbours),
            "reflected (bypass {bypass})"
        );
        let pass =
            |cell, sel, layer: &Layer| u64::from(view_shadow_count(cell, sel, layer)) * TRIANGLES;
        let accepting = Layer::over(0.0, 0.0, 30.0);
        let rejecting = Layer::over(60.0, 60.0, 10.0);
        assert_eq!(
            pass(cell_a, sel_a, &accepting) - pass(cell_b, sel_b, &accepting),
            TRIANGLES
        );
        assert_eq!(pass(cell_a, sel_a, &rejecting), 0);
        assert_eq!(pass(cell_b, sel_b, &rejecting), 0);

        println!(
            "casters at pivot depth {depth:+.2} m, bypass {bypass}: main instances {} -> {} \
             ({} -> {} B), Sun triangles fine {} -> {}, missed {} -> {}, coarse-by-impostor \
             {} -> {}, reflected accepting {} -> {}, reflected rejecting {} -> {}",
            b.instances.len(),
            a.instances.len(),
            b.instances.len() * INSTANCE_BYTES,
            a.instances.len() * INSTANCE_BYTES,
            count(&b, &fine, true),
            count(&a, &fine, true),
            count(&b, &missed, true),
            count(&a, &missed, true),
            count(&b, &coarse, true),
            count(&a, &coarse, true),
            pass(cell_b, sel_b, &accepting),
            pass(cell_a, sel_a, &accepting),
            pass(cell_b, sel_b, &rejecting),
            pass(cell_a, sel_a, &rejecting),
        );
    }
}

#[test]
fn foliage_near_plane_casters_keep_rear_plants_out_when_culling_is_bypassed() {
    let stand = mixed_cell(false);
    let pad = wind_displacement_bound([0.0, 0.0]);
    // Poses where every neighbour but the off-screen caster has its pivot in the near guard.
    for depth in [0.005, 0.0, -0.06, EXIT] {
        let v = stand.view(main_view(depth), true);
        let s = Track::cold(stand.plants.len())
            .main(stand.batch(full(), true), v, stand.cell(pad))
            .0;
        assert_eq!(
            s.len(),
            1,
            "pose {depth}: only the off-screen caster may stage"
        );
        assert_is(&s[0], &stand.plants[5], "off-screen caster");
    }
}
