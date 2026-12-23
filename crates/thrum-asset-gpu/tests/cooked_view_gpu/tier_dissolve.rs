//! VEGETATION WP19: plants blend detail continuously, on this device, through the production
//! foliage and impostor pipelines.
//!
//! - A complementary Full and Reduced pair of the same plant, at Full weights 0, 0.25, 0.5, 0.75
//!   and 1, keeps its whole interior covered by exactly one tier in the main view, a mirror view
//!   and fine Sun depth, and its mean luminance moves monotonically between the tier colours.
//! - Paired with a shadow-casting crown impostor, geometry casts only the fine Sun layers and the
//!   impostor alone casts the coarse ones.
//! - A terminal tuft sinking into its root shrinks its covered pixels and shadow monotonically
//!   to zero; it arrives with invalid C07 motion and then draws valid motion while rising and
//!   sinking. The scene keeps its single material hook point.
//! - Two neighbours in one batch keep their own colours (WP13) as solid and cutout geometry, as
//!   impostors and where the two overlap, in the main and mirror views.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::support::{Fixture, LIGHT, Scene, Stage, Witness, World, camera};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedMaterial, CrownImpostorBatch, CrownView, CrownViewTable,
    Drawn, FoliageBatch, FoliageDetailBand, FoliageDraws, FoliageInstance, MeshPlacement,
    await_drawn,
};
use thrum_render::{
    capabilities::DeviceCapabilities,
    contribution::{SecondaryViewRequest, ViewAir, material_hook_point},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};

const SIDE: u32 = 96;
const MIRROR: u32 = 32;
/// Vertical field of view of [`camera`], in radians.
const FOV_Y: f32 = 0.92;
const REFERENCE_PX: f32 = 720.0;
const CROWN_M: f32 = 1.0;
const PIVOT_M: f32 = 0.5;
const PLANT: u64 = 0x19_0001;
const EYE: [f32; 3] = [0.8, 1.6, 3.2];
/// The mirror camera, on the main camera's vertical (as a secondary view must be), lower down.
const MIRROR_EYE: [f32; 3] = [0.8, 0.9, 3.2];
const TARGET: [f32; 3] = [0.0, 0.4, -0.3];
const TARGET_AHEAD: [f32; 3] = [0.0, 0.5, 0.0];
const INVALID_MOTION: f32 = 65_504.0;
/// A low Sun from the side, so the plant's shadow falls across visible ground beside it.
const SIDE_SUN: FrameLighting = FrameLighting::Photometric(PhotometricEnvironment {
    toward_sun: [0.894_427_2, 0.447_213_6, 0.0],
    sun_lux: 50_000.0,
    sun_colour: [1.0; 3],
    ambient_lux: [1500.0; 3],
    background_radiance: [0.1; 3],
});
const FULL_COLOUR: [f32; 4] = [1.0, 0.8, 0.3, 1.0];
const REDUCED_COLOUR: [f32; 4] = [0.12, 0.25, 1.0, 1.0];

/// Projected height of the plant's crown from `eye`, as staging measures it.
fn projected_px(eye: [f32; 3], scale: f32) -> f32 {
    let pivot = glam::Vec3::new(0.0, PIVOT_M * scale, 0.0);
    let r = (glam::Vec3::from_array(eye) - pivot).length();
    CROWN_M * scale * 0.5 * REFERENCE_PX / (0.5 * FOV_Y).tan() / r
}

/// `t` in `[0, 1]` with `smoothstep(0, 1, t) = w`.
fn inverse_smoothstep(w: f32) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..40 {
        let mid = f32::midpoint(lo, hi);
        if mid * mid * (3.0 - 2.0 * mid) < w {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f32::midpoint(lo, hi)
}

fn plants(cutout: bool) -> FoliageBatch {
    FoliageBatch {
        wind_mask: "textures/white".into(),
        wind: [0.0; 2],
        cutout,
        instances: vec![FoliageInstance {
            id: PLANT,
            root: [0.0; 3],
            scale: 1.0,
            yaw_degrees: 0.0,
        }],
    }
}

fn band(min: f32, max: f32) -> FoliageDetailBand {
    FoliageDetailBand {
        min_proj_px: min,
        max_proj_px: max,
        hysteresis_px: 0.0,
        crown_height_m: CROWN_M,
        crown_pivot_y_m: PIVOT_M,
    }
}

fn coloured(colour: [f32; 4]) -> CookedMaterial {
    CookedMaterial {
        base_colour: colour,
        ..CookedMaterial::default()
    }
}

/// The rock turned over and scaled 40 times: a lit ground disc about 20 m across with its top
/// near y = 0, receiving the plant's shadow.
fn ground() -> MeshPlacement {
    MeshPlacement::new("meshes/rock", "textures/white")
        .rotate_degrees([0.0, 0.0, 1.0], 180.0)
        .scale(40.0)
        .at([0.0, -33.0, 0.0])
}

/// Full above `full_px` and Reduced below it, crossing over across `width` px.
fn pair(full_px: f32, width: f32) -> Vec<MeshPlacement> {
    vec![
        MeshPlacement::new("meshes/rock", "textures/white")
            .material(coloured(FULL_COLOUR))
            .foliage(plants(false))
            .foliage_detail(band(full_px, f32::INFINITY))
            .foliage_crossover_px(width),
        MeshPlacement::new("meshes/rock", "textures/white")
            .material(coloured(REDUCED_COLOUR))
            .foliage(plants(false))
            .foliage_detail(band(1.0, full_px)),
        ground(),
    ]
}

fn luminance(p: &[f32; 8]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn same_colour(a: &[f32; 8], b: &[f32; 8]) -> bool {
    (0..3).all(|c| (a[c] - b[c]).abs() <= 0.02 * a[c].abs().max(b[c].abs()) + 1e-4)
}

/// Pixels the plant covers: its depth differs from the bare ground's.
fn mask(observed: &[[f32; 8]], bare: &[[f32; 8]]) -> Vec<bool> {
    observed
        .iter()
        .zip(bare)
        .map(|(o, b)| (o[4] - b[4]).abs() > 1e-7)
        .collect()
}

/// Mask pixels whose four neighbours are in the mask too.
fn interior(mask: &[bool], side: usize) -> Vec<usize> {
    (0..mask.len())
        .filter(|&i| {
            let (x, y) = (i % side, i / side);
            x > 0
                && y > 0
                && x + 1 < side
                && y + 1 < side
                && [i - 1, i + 1, i - side, i + side, i]
                    .iter()
                    .all(|&j| mask[j])
        })
        .collect()
}

pub(super) fn prove(caps: &DeviceCapabilities, device: &wgpu::Device, queue: &wgpu::Queue) {
    let fixture = Fixture {
        caps,
        device,
        queue,
    };
    complementary_pair(&fixture);
    coarse_sun_on_the_impostor(&fixture);
    terminal_root_sink(&fixture);
    terminal_motion(caps, device, queue);
    planting_colours(&fixture);
}

/// Two neighbours of one batch, left and right of the view's middle.
fn neighbours() -> Vec<FoliageInstance> {
    [(1, -0.95), (2, 0.95)]
        .map(|(id, x)| FoliageInstance {
            id,
            root: [x, 0.0, 0.0],
            scale: 1.0,
            yaw_degrees: 0.0,
        })
        .into()
}

/// How the WP13 neighbours are drawn.
#[derive(Clone, Copy, Debug)]
enum Drawing {
    Solid,
    Cutout,
    Overlap,
    Impostor,
}

/// Assigning two colours in one batch draws each plant exactly as a batch whose material has that
/// colour draws it, over the same depth, and swapping them exchanges only the two plants.
#[expect(
    clippy::print_stderr,
    reason = "the measured lines are the WP13 evidence"
)]
fn planting_colours(fixture: &Fixture<'_>) {
    // Channels an unorm8 holds exactly, so the material factor is the same number.
    const LEFT: [f32; 3] = [1.0, 0.2, 0.0];
    const RIGHT: [f32; 3] = [0.2, 0.4, 0.8];
    let (eye, mirror_eye) = ([0.0, 1.6, 3.6], [0.0, 0.9, 3.6]);
    let (main_view, mirror_view) = (camera(eye, TARGET_AHEAD), camera(mirror_eye, TARGET_AHEAD));
    let mirror = || {
        Witness::View(Box::new(
            SecondaryViewRequest::new(&mirror_view, [SIDE; 2], None, ViewAir::Camera)
                .expect("mirror request"),
        ))
    };
    let main = || Witness::Main;
    let views: [ViewArm<'_>; 2] = [
        ("main", SIDE, &main, eye),
        ("mirror", SIDE, &mirror, mirror_eye),
    ];
    for (name, side, witness, eye) in views {
        let side = side as usize;
        let mut stage = fixture.stage(&main_view, SIDE, SIDE_SUN);
        let p = projected_px(eye, 1.0);
        for drawing in [
            Drawing::Solid,
            Drawing::Cutout,
            Drawing::Overlap,
            Drawing::Impostor,
        ] {
            let mut draw = |material: [f32; 3], colours: &[(u64, [f32; 3])]| {
                let factor = [material[0], material[1], material[2], 1.0];
                let mut placements = vec![ground()];
                if !matches!(drawing, Drawing::Impostor) {
                    placements.push(
                        MeshPlacement::new("meshes/rock", "textures/white")
                            .material(coloured(factor))
                            .foliage(FoliageBatch {
                                instances: neighbours(),
                                ..plants(matches!(drawing, Drawing::Cutout))
                            })
                            .foliage_detail(band(
                                if matches!(drawing, Drawing::Overlap) {
                                    0.5 * p
                                } else {
                                    0.0
                                },
                                f32::INFINITY,
                            )),
                    );
                }
                let configure = |config: &mut CookedConfig| {
                    if matches!(drawing, Drawing::Overlap | Drawing::Impostor) {
                        let transition = if matches!(drawing, Drawing::Overlap) {
                            (0.5 * p, 1.5 * p)
                        } else {
                            (0.0, 0.0)
                        };
                        config.crown_impostors.push(CrownImpostorBatch {
                            instances: neighbours(),
                            colour_factor: factor,
                            max_proj_px: 1.5 * p,
                            ..crown_impostor(false, transition)
                        });
                    }
                    config
                        .set_foliage_colours(colours.iter().copied())
                        .expect("valid colours");
                };
                stage
                    .observe(
                        witness(),
                        Scene {
                            placements,
                            configure: &configure,
                            light: SIDE_SUN,
                            settle: 2,
                        },
                    )
                    .pixels
            };
            let white = [1.0; 3];
            let assigned = draw(white, &[(1, LEFT), (2, RIGHT)]);
            let swapped = draw(white, &[(1, RIGHT), (2, LEFT)]);
            let left = draw(LEFT, &[]);
            let right = draw(RIGHT, &[]);
            let black = draw(white, &[(1, [0.0; 3]), (2, [0.0; 3])]);
            let half = |i: usize| i % side < side / 2;
            let mut plants = [0_usize; 2];
            for i in 0..assigned.len() {
                let (own, other) = if half(i) {
                    (&left, &right)
                } else {
                    (&right, &left)
                };
                assert!(
                    close(&assigned[i], &own[i]) && close(&swapped[i], &other[i]),
                    "{name} {drawing:?} pixel {i}: {:?} and {:?} against {:?} and {:?}",
                    assigned[i],
                    swapped[i],
                    own[i],
                    other[i]
                );
                assert_eq!(
                    black[i][4], assigned[i][4],
                    "{name} {drawing:?}: depth moved"
                );
                if !same_colour(&left[i], &right[i]) {
                    plants[usize::from(!half(i))] += 1;
                    assert!(
                        luminance(&black[i]) < luminance(&own[i]),
                        "{name} {drawing:?} pixel {i}: a black plant is darker"
                    );
                }
            }
            eprintln!("wp13 colours {name} {drawing:?}: {plants:?} plant px");
            assert!(plants.iter().all(|&count| count > 40), "{plants:?}");
        }
    }
}

/// Equal colour and depth, within float rounding of one extra multiply.
fn close(a: &[f32; 8], b: &[f32; 8]) -> bool {
    a[4].to_bits() == b[4].to_bits()
        && (0..3).all(|c| (a[c] - b[c]).abs() <= 1e-3 * a[c].abs().max(b[c].abs()) + 1e-5)
}

/// A witnessed view: its name, side, witness and eye.
type ViewArm<'a> = (&'static str, u32, &'a dyn Fn() -> Witness, [f32; 3]);

#[expect(
    clippy::print_stderr,
    reason = "the measured lines are the WP19 evidence"
)]
fn complementary_pair(fixture: &Fixture<'_>) {
    let main_view = camera(EYE, TARGET);
    let mirror_view = camera(MIRROR_EYE, TARGET);
    let configure = |config: &mut CookedConfig| config.observe_foliage_coverage();
    // Only the detail thresholds change between arms, so every arm shares one host per view.
    let draw = |stage: &mut Stage<'_>, placements: Vec<MeshPlacement>, witness: Witness| {
        stage.observe(
            witness,
            Scene {
                placements,
                configure: &configure,
                light: SIDE_SUN,
                settle: 2,
            },
        )
    };
    let mirror = || {
        Witness::View(Box::new(
            SecondaryViewRequest::new(&mirror_view, [MIRROR; 2], None, ViewAir::Camera)
                .expect("mirror request")
                .with_shadows(2, 64.0)
                .expect("mirror shadows"),
        ))
    };
    let weights = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
    // Full's crossover is centred on full_px: place the plant's size at fraction t across it.
    // The ends sit just past the ramp so the pure arms are exactly pure.
    let full_px = |p: f32, w: f32| {
        let width = 0.4 * p;
        let t = match w {
            0.0 => -0.2,
            1.0 => 1.2,
            _ => inverse_smoothstep(w),
        };
        p - width * (t - 0.5)
    };
    let main = || Witness::Main;
    let witnesses: [ViewArm<'_>; 2] = [
        ("main", SIDE, &main, EYE),
        ("mirror", MIRROR, &mirror, MIRROR_EYE),
    ];
    for (name, side, witness, eye) in witnesses {
        // Each view measures its own projected size: place its weights on it.
        let p = projected_px(eye, 1.0);
        let side = side as usize;
        let mut stage = fixture.stage(&main_view, SIDE, SIDE_SUN);
        let bare = draw(&mut stage, vec![ground()], witness()).pixels;
        let arms: Vec<_> = weights
            .iter()
            .map(|&w| draw(&mut stage, pair(full_px(p, w), 0.4 * p), witness()))
            .collect();
        let pure_reduced = &arms[0].pixels;
        let pure_full = &arms[4].pixels;
        let plant = mask(pure_full, &bare);
        assert_eq!(
            plant,
            mask(pure_reduced, &bare),
            "{name}: the tiers share a silhouette"
        );
        let inside = interior(&plant, side);
        assert!(inside.len() > 20, "{name}: interior of {} px", inside.len());
        let (la, lb) = inside.iter().fold((0.0, 0.0), |(a, b), &i| {
            (
                a + luminance(&pure_full[i]),
                b + luminance(&pure_reduced[i]),
            )
        });
        assert!(
            la > 1.5 * lb,
            "{name}: distinct tier colours ({la} vs {lb})"
        );
        // Shadow of the plant on the ground: pixels outside it that differ from bare ground.
        let shadow: Vec<usize> = (0..plant.len())
            .filter(|&i| !plant[i] && !same_colour(&pure_full[i], &bare[i]))
            .collect();
        let mut means = Vec::new();
        for (arm, &w) in arms.iter().zip(&weights) {
            let px = &arm.pixels;
            assert_eq!(
                mask(px, &bare),
                plant,
                "{name} w {w}: a hole in the union silhouette"
            );
            let mut full = 0;
            for &i in &inside {
                let is_full = same_colour(&px[i], &pure_full[i]);
                let is_reduced = same_colour(&px[i], &pure_reduced[i]);
                assert!(
                    is_full || is_reduced,
                    "{name} w {w}: pixel {i} {:?} is neither tier ({:?}, {:?})",
                    &px[i][..3],
                    &pure_full[i][..3],
                    &pure_reduced[i][..3]
                );
                full += usize::from(is_full);
            }
            let mean = inside.iter().map(|&i| luminance(&px[i])).sum::<f32>() / inside.len() as f32;
            let fraction = full as f32 / inside.len() as f32;
            // Fine Sun depth: both tiers cast complementary halves, so the shadow is unchanged.
            let shadow_moved = shadow
                .iter()
                .filter(|&&i| !same_colour(&px[i], &pure_full[i]))
                .count();
            let lit_moved = (0..plant.len())
                .filter(|&i| !plant[i] && !same_colour(&px[i], &pure_full[i]))
                .count();
            let coverage = arm
                .coverage
                .map(|c| (c.covered_pixels, c.covered_fragments));
            eprintln!(
                "wp19 pair {name} w {w:.2}: interior {} px, Full {fraction:.3}, mean luminance \
                 {mean:.5}, shadow {} px ({shadow_moved} moved), ground changed {lit_moved} px, \
                 coverage replay {coverage:?}",
                inside.len(),
                shadow.len()
            );
            assert_eq!(
                lit_moved, 0,
                "{name} w {w}: Sun depth lost or doubled coverage"
            );
            if name == "main" {
                let pure = arms[4].coverage.expect("coverage replay");
                let here = arm.coverage.expect("coverage replay");
                assert_eq!(
                    (here.covered_pixels, here.covered_fragments),
                    (pure.covered_pixels, pure.covered_fragments),
                    "w {w}: the union covers each fragment exactly once"
                );
            }
            means.push((w, fraction, mean));
        }
        assert!(
            !shadow.is_empty() || name == "mirror",
            "{name}: the plant must cast a visible shadow"
        );
        assert_eq!(means[0].1, 0.0, "{name}: weight 0 is pure Reduced");
        assert_eq!(means[4].1, 1.0, "{name}: weight 1 is pure Full");
        for pair in means.windows(2) {
            assert!(
                pair[1].2 > pair[0].2 && pair[1].1 > pair[0].1,
                "{name}: luminance must rise monotonically with Full's weight: {means:?}"
            );
        }
    }
}

fn crown_impostor(casts: bool, transition: (f32, f32)) -> CrownImpostorBatch {
    let table = CrownViewTable::new(
        [0.0, PIVOT_M, 0.0],
        [1, 1],
        vec![CrownView {
            direction: [0.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            extent_m: [CROWN_M, CROWN_M],
            depth_m: [-0.5, 0.5],
            tile: [0, 0, 1, 1],
        }],
        vec![[0, 0, 0]],
    )
    .expect("view table");
    CrownImpostorBatch {
        species: "wp19-square".into(),
        colour_atlas: "textures/white".into(),
        data_atlas: "textures/white".into(),
        view_table: Arc::new(table),
        instances: plants(false).instances,
        max_proj_px: transition.1,
        hysteresis_px: 0.0,
        transition_band_px: transition,
        colour_factor: [0.3, 0.9, 0.3, 1.0],
        roughness: 0.8,
        wind: [0.0, 0.0],
        casts_shadows: casts,
    }
}

#[expect(
    clippy::print_stderr,
    reason = "the measured lines are the WP19 evidence"
)]
fn coarse_sun_on_the_impostor(fixture: &Fixture<'_>) {
    // Two cascades over 12 m: the near one fine enough for the 1 m crown's geometry
    // (at least 1/8 of its width), the far one too coarse.
    let view = camera(EYE, TARGET)
        .with_sun_shadow_profile(2, 12.0)
        .expect("profile");
    let p = projected_px(EYE, 1.0);
    // A 3 m crown: geometry casts a layer up to 24 m wide.
    let big = || FoliageBatch {
        instances: vec![FoliageInstance {
            scale: 3.0,
            ..plants(false).instances[0]
        }],
        ..plants(false)
    };
    let mut stage = fixture.stage(&view, SIDE, LIGHT);
    let mut draw = |impostor: Option<CrownImpostorBatch>| {
        let full = MeshPlacement::new("meshes/rock", "textures/white")
            .foliage(big())
            .foliage_detail(band(0.0, f32::INFINITY));
        let configure = move |config: &mut CookedConfig| {
            config.crown_impostors.extend(impostor.clone());
        };
        let observed = stage.observe(
            Witness::Main,
            Scene {
                placements: vec![full, ground()],
                configure: &configure,
                light: LIGHT,
                settle: 2,
            },
        );
        observed.foliage.expect("foliage draws")
    };
    // Geometry alone casts every Sun layer it reaches.
    let alone = draw(None);
    // Paired with a shadow-casting impostor whose band lies far below the plant's size, so the
    // impostor is never drawn in the view and only casts where the geometry is too fine.
    let mut impostor = crown_impostor(true, (0.05 * p, 0.1 * p));
    impostor.instances = big().instances;
    let paired = draw(Some(impostor));
    // `sun` counts geometry and impostor Sun passes together.
    let geometry = paired.sun - paired.impostor_sun;
    eprintln!(
        "wp19 coarse: geometry alone casts {} Sun passes; paired, geometry casts {geometry} and \
         the impostor {}; impostor main instances {}",
        alone.sun, paired.impostor_sun, paired.impostor_instances
    );
    assert_eq!(alone.impostor_sun, 0);
    assert_eq!(
        paired.impostor_instances, 0,
        "the impostor is not drawn in the view"
    );
    assert!(geometry > 0, "geometry keeps the fine Sun layers");
    assert!(
        paired.impostor_sun > 0,
        "the impostor casts the coarse Sun layers"
    );
    assert!(geometry < alone.sun, "geometry leaves the coarse layers");
    assert_eq!(
        geometry + paired.impostor_sun,
        alone.sun,
        "each Sun pass is cast by exactly one representation"
    );
}

/// Draw a terminal tuft whose cutoff is `min_px`, without dispersion.
fn tuft(min_px: f32) -> MeshPlacement {
    MeshPlacement::new("meshes/rock", "textures/white")
        .foliage(FoliageBatch {
            instances: vec![FoliageInstance {
                id: PLANT + 1,
                root: [0.0; 3],
                scale: 1.0,
                yaw_degrees: 0.0,
            }],
            ..plants(false)
        })
        .foliage_detail(band(min_px, f32::INFINITY))
        .foliage_dispersion(0.0)
}

#[expect(
    clippy::print_stderr,
    reason = "the measured lines are the WP19 evidence"
)]
fn terminal_root_sink(fixture: &Fixture<'_>) {
    let view = camera(EYE, TARGET);
    let p = projected_px(EYE, 1.0);
    let mut stage = fixture.stage(&view, SIDE, SIDE_SUN);
    let mut draw = |placements: Vec<MeshPlacement>| {
        stage.observe(
            Witness::Main,
            Scene {
                placements,
                configure: &|_| {},
                light: SIDE_SUN,
                settle: 2,
            },
        )
    };
    let bare = draw(vec![ground()]).pixels;
    let mut last: Option<(usize, usize)> = None;
    let mut standing: Option<Vec<bool>> = None;
    // Sink weights 1, 0.75, 0.5, 0.25, then past the fade: the plant stands whole at its
    // cutoff and sinks away at 0.7 of it.
    for (s, t) in [
        (1.0, 1.1),
        (0.75, inverse_smoothstep(0.75)),
        (0.5, 0.5),
        (0.25, inverse_smoothstep(0.25)),
        (0.0, -0.05),
    ] {
        let min_px = p / (0.7 + 0.3 * t);
        let observed = draw(vec![tuft(min_px), ground()]);
        let px = &observed.pixels;
        let plant = mask(px, &bare);
        let covered = plant.iter().filter(|&&m| m).count();
        // Shadow on ground the standing tuft leaves visible, so sinking uncovers none.
        let standing = standing.get_or_insert_with(|| plant.clone());
        let shadow = (0..px.len())
            .filter(|&i| !standing[i] && !plant[i] && !same_colour(&px[i], &bare[i]))
            .count();
        let draws: FoliageDraws = observed.foliage.clone().unwrap_or_default();
        eprintln!(
            "wp19 sink {s:.2}: covered {covered} px, shadow {shadow} px, terminal fading {}, \
             reference height {} px",
            draws.terminal_fading, draws.reference_height_px
        );
        if s > 0.0 && s < 1.0 {
            assert_eq!(draws.terminal_fading, 1, "sink {s}: the tuft is fading");
            assert_eq!(draws.reference_height_px, REFERENCE_PX);
        }
        if let Some((c, sh)) = last {
            assert!(
                covered < c || covered == 0,
                "sink {s}: covered {c} -> {covered}"
            );
            assert!(shadow <= sh, "sink {s}: shadow {sh} -> {shadow}");
        } else {
            assert!(
                covered > 20 && shadow > 0,
                "the standing tuft must be seen and cast"
            );
        }
        last = Some((covered, shadow));
    }
    assert_eq!(
        last,
        Some((0, 0)),
        "the sunk tuft covers nothing and casts nothing"
    );
}

struct Moving(Arc<Mutex<SyntheticView>>, FrameLighting);
impl SceneSource<SourceTick> for Moving {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: *self.0.lock().expect("view"),
            lighting: self.1,
        })
    }
}

/// Encode and submit one frame, and read its reconstruction motion input.
fn motion_frame(
    host: &mut FrameHost<World, Moving>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Vec<[f32; 2]> {
    let (texture, buffer) =
        thrum_test_support::wait::until("wp19 frame", Duration::from_secs(2), || {
            let advanced = host.advance(Duration::from_secs(3)).expect("advance");
            if !advanced.can_acquire_serial() {
                return None;
            }
            let frame = advanced.encode_scene().expect("encode");
            if !frame.can_acquire_surface() {
                return None;
            }
            let texture = frame
                .reconstruction_motion_witness()
                .expect("real motion input")
                .clone();
            assert!(frame.submit(None).expect("submit").submitted);
            let buffer = thrum_test_support::readback::texture(
                device,
                queue,
                &texture,
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            Some((texture, buffer))
        });
    let row = texture.width() as usize * 4;
    buffer
        .chunks_exact(row)
        .take(SIDE as usize)
        .flat_map(|line| {
            line[..SIDE as usize * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        half::f16::from_le_bytes([p[0], p[1]]).to_f32(),
                        half::f16::from_le_bytes([p[2], p[3]]).to_f32(),
                    ]
                })
        })
        .collect()
}

fn invalid(motion: &[[f32; 2]]) -> usize {
    motion
        .iter()
        .filter(|m| (m[0] - INVALID_MOTION).abs() <= 1.0 || (m[1] - INVALID_MOTION).abs() <= 1.0)
        .count()
}

#[expect(
    clippy::print_stderr,
    reason = "the measured lines are the WP19 evidence"
)]
fn terminal_motion(caps: &DeviceCapabilities, device: &wgpu::Device, queue: &wgpu::Queue) {
    let along = |k: f32| {
        // The eye on the line from the plant through EYE, at k times EYE's distance.
        let pivot = glam::Vec3::new(0.0, PIVOT_M, 0.0);
        let eye = pivot + (glam::Vec3::from_array(EYE) - pivot) * k;
        let target = pivot + (glam::Vec3::from_array(TARGET) - pivot) * k;
        (eye.to_array(), target.to_array())
    };
    let p = projected_px(EYE, 1.0);
    // Cutoff at the size seen from EYE: whole closer than EYE, sunk away beyond 1/0.7 of it.
    let min_px = p;
    let view_at = |k: f32| {
        let (eye, target) = along(k);
        camera(eye, target)
    };
    let shared = Arc::new(Mutex::new(view_at(1.6)));
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view_at(1.6);
    scene.sun_shadows = true;
    scene.instances[0].deactivate();
    let mut host = pollster::block_on(FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [SIDE; 2],
            // A surface, so each recording is acquired and submitted like a presented frame.
            surface: Some(SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent: [SIDE; 2],
            }),
        },
        World,
        Moving(Arc::clone(&shared), LIGHT),
        scene,
        1.0,
    ))
    .expect("host");
    let config = CookedConfig::new(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"),
        vec![tuft(min_px), ground()],
    );
    let cooked = CookedAssets::new(config).expect("cooked");
    let stats = cooked.stats();
    host.set_scene_contribution(Box::new(cooked))
        .expect("contribution");
    await_drawn(&mut host, &stats, Drawn::Any).expect("drawn");
    let source = host.scene_shader_source().expect("scene source").to_owned();
    assert!(
        material_hook_point(&source).is_ok(),
        "the scene keeps exactly one material hook point"
    );
    // Away: 1.6 × the distance (size 0.625 of the cutoff, below the 0.7 fade foot).
    let mut baseline = 0;
    for _ in 0..4 {
        baseline = invalid(&motion_frame(&mut host, device, queue));
    }
    let mut report = vec![format!("away: {baseline} invalid px")];
    // Arrive at 1.3 (size 0.77 of the cutoff, sinking), rise toward 1.05, then sink back to 1.35.
    let path = [1.3_f32, 1.22, 1.15, 1.08, 1.05, 1.12, 1.2, 1.28, 1.35];
    for (step, &k) in path.iter().enumerate() {
        *shared.lock().expect("view") = view_at(k);
        let motion = motion_frame(&mut host, device, queue);
        let bad = invalid(&motion);
        let fading = stats
            .lock()
            .expect("stats")
            .foliage_draws
            .as_ref()
            .map_or(0, |d| d.terminal_fading);
        report.push(format!(
            "k {k:.2}: {bad} invalid px, terminal fading {fading}"
        ));
        if step == 0 {
            assert!(
                bad > baseline,
                "arrival must mark C07 correspondence invalid ({bad} vs {baseline})"
            );
        } else {
            assert_eq!(bad, baseline, "k {k}: rising and sinking draw valid motion");
        }
    }
    eprintln!("wp19 motion: {}", report.join("; "));
}
