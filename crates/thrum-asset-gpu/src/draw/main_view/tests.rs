use std::time::Duration;

use glam::{Mat4, Vec3, Vec4};
use thrum_render::contribution::{ContributionFrame, EffectTime, SunLayers};

use super::*;
use crate::MeshLod;
use crate::RigidCulling::{self, Bypassed, Enabled};
use crate::lod::{ViewVolume, inside_plane, jitter_margin};

const EXTENT: [u32; 2] = [1920, 1080];

fn frame(camera: Vec3, target: Vec3, extent: [u32; 2]) -> ContributionFrame {
    let aspect = extent[0] as f32 / extent[1] as f32;
    let projection = glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60_f32.to_radians(),
        aspect,
        0.1,
    );
    let view_proj = projection * glam::camera::rh::view::look_at_mat4(camera, target, Vec3::Y);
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
        view_proj: view_proj.to_cols_array_2d(),
        unjittered_view_proj: view_proj.to_cols_array_2d(),
        sun_casters: None,
        lamps: thrum_render::contribution::LampsReached::default(),
        sun_layers: SunLayers::default(),
        render_extent: extent,
        view_uniform_offset: 0,
        camera: camera.to_array(),
        generation: 1,
        history_reset: false,
    }
}

fn placed(level: Option<usize>, centre: Vec3) -> MainView {
    MainView::new(level, 36, Some((centre - 0.5, centre + 0.5)))
}

fn levels(lod: &MeshLod) -> impl Iterator<Item = usize> + '_ {
    lod.levels.iter().map(|&(index, _)| index)
}

/// Select the way the cooked draw does: ungrouped placements, then each surface's level.
fn select_all(
    meshes: &[MainView],
    lods: &[MeshLod],
    frame: &ContributionFrame,
    culling: RigidCulling,
) {
    select(meshes, frame, culling);
    let view = ViewVolume::new(frame);
    for lod in lods {
        let (level, inside) = lod.select(frame, &view);
        select_surface(
            meshes,
            levels(lod),
            Some(lod.levels[level].0),
            inside,
            culling,
        );
    }
}

fn report_all(meshes: &[MainView], lods: &[MeshLod], samples: &mut Vec<crate::MeshLodSample>) {
    for (surface, lod) in lods.iter().enumerate() {
        report(meshes, surface, levels(lod).enumerate(), samples);
    }
}

/// A forward-facing camera at the origin looking down -Z, with a pillar ahead, one behind, one
/// to the side and a single-level surface behind.
fn scene() -> (Vec<MainView>, Vec<MeshLod>) {
    let meshes = vec![
        placed(None, Vec3::new(0.0, 0.0, -10.0)),
        placed(None, Vec3::new(0.0, 0.0, 10.0)),
        placed(None, Vec3::new(40.0, 0.0, -5.0)),
        placed(Some(0), Vec3::new(0.0, 0.0, 12.0)),
        MainView::new(None, 0, Some((Vec3::splat(-1.0), Vec3::splat(1.0)))),
    ];
    let lods = vec![MeshLod {
        levels: vec![(3, 0.0)],
        min: [-0.5, -0.5, 11.5],
        max: [0.5, 0.5, 12.5],
        pixel_error: 1.0,
    }];
    (meshes, lods)
}

fn visible(meshes: &[MainView]) -> Vec<bool> {
    meshes.iter().map(|mesh| mesh.visible.get()).collect()
}

#[test]
fn off_camera_static_placements_skip_the_main_view_and_keep_auxiliary_work() {
    let (meshes, lods) = scene();
    select_all(
        &meshes,
        &lods,
        &frame(Vec3::ZERO, Vec3::NEG_Z, EXTENT),
        Enabled,
    );
    assert_eq!(visible(&meshes), [true, false, false, false, false]);
    // Every ordinary placement and the surface's only level still cast, reflect and trace.
    assert!(meshes.iter().all(|mesh| mesh.auxiliary));
    assert_eq!(
        count(&meshes),
        RigidMainView {
            submitted: 1,
            culled: 4,
            triangles: 12,
        }
    );
    let mut samples = Vec::new();
    report_all(&meshes, &lods, &mut samples);
    assert_eq!(
        samples,
        [crate::MeshLodSample {
            surface: 0,
            level: 0,
            visible: false,
            triangles: 0,
            history_valid: false,
        }]
    );

    // Turning in place brings the placements behind into view, and the forward one leaves.
    select_all(&meshes, &lods, &frame(Vec3::ZERO, Vec3::Z, EXTENT), Enabled);
    assert_eq!(visible(&meshes), [false, true, false, true, false]);
    assert_eq!(
        count(&meshes),
        RigidMainView {
            submitted: 2,
            culled: 3,
            triangles: 24,
        }
    );
    // The unculled control submits every selected placement that has triangles.
    select_all(
        &meshes,
        &lods,
        &frame(Vec3::ZERO, Vec3::Z, EXTENT),
        Bypassed,
    );
    assert_eq!(visible(&meshes), [true, true, true, true, false]);
    // A placement without a box to test stays drawn.
    let unbounded = [MainView::new(None, 3, None)];
    select_all(
        &unbounded,
        &[],
        &frame(Vec3::ZERO, Vec3::Z, EXTENT),
        Enabled,
    );
    assert!(unbounded[0].visible.get());
}

fn halton(mut index: u32, base: u32) -> f32 {
    let mut fraction = 1.0;
    let mut result = 0.0;
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}

/// Whether the plane test on `matrix` with no margin keeps the box.
fn raster_keeps(matrix: Mat4, min: Vec3, max: Vec3) -> bool {
    let [x, y, z, w] = std::array::from_fn(|row| matrix.row(row));
    [w + x, w - x, w + y, w - y, z, w - z]
        .into_iter()
        .all(|plane: Vec4| inside_plane(plane, min, max))
}

#[test]
fn off_camera_static_visibility_is_constant_across_halton_phases_and_keeps_jittered_edges() {
    for extent in [EXTENT, [64, 36]] {
        let mut base = frame(Vec3::ZERO, Vec3::NEG_Z, extent);
        let unjittered = Mat4::from_cols_array_2d(&base.unjittered_view_proj);
        let inverse = unjittered.inverse();
        let pixel = [2.0 / extent[0] as f32, 2.0 / extent[1] as f32];
        let [pad_x, pad_y] = jitter_margin(extent);
        assert!(pad_x >= pixel[0] * 0.5 && pad_y >= pixel[1] * 0.5);
        // Small boxes straddling and just beyond each screen edge, at several depths.
        let mut boxes = Vec::new();
        for depth in [0.2_f32, 0.05, 0.002] {
            for offset in [-2.0_f32, -0.5, -0.25, 0.0, 0.25, 0.49, 0.75, 4.0, 20.0] {
                for (edge, axis) in [(1.0, 0), (-1.0, 0), (1.0, 1), (-1.0, 1)] {
                    let mut ndc = Vec3::new(0.0, 0.0, depth);
                    ndc[axis] = edge * (1.0 + offset * pixel[axis]);
                    let centre = inverse.project_point3(ndc);
                    let half = 0.0001 * centre.length();
                    boxes.push((centre - half, centre + half));
                }
            }
        }
        let expected: Vec<bool> = {
            let view = ViewVolume::new(&base);
            boxes
                .iter()
                .map(|&(min, max)| view.contains(min, max))
                .collect()
        };
        // The beyond-the-margin boxes are culled, so the test is not vacuous.
        assert!(expected.iter().any(|kept| !kept));
        assert!(expected.iter().any(|kept| *kept));
        for phase in 1..=32 {
            let jitter = Vec3::new(
                (halton(phase, 2) - 0.5) * pixel[0],
                (halton(phase, 3) - 0.5) * pixel[1],
                0.0,
            );
            let jittered = Mat4::from_translation(jitter) * unjittered;
            base.view_proj = jittered.to_cols_array_2d();
            let view = ViewVolume::new(&base);
            for (&(min, max), &kept) in boxes.iter().zip(&expected) {
                assert_eq!(view.contains(min, max), kept, "phase {phase}");
                if raster_keeps(jittered, min, max) {
                    assert!(kept, "phase {phase} rasterizes a box the view culled");
                }
            }
        }
    }
}

/// Run one frame the way the cooked contribution does: select, read history, then accept.
fn submit(meshes: &[MainView], lods: &[MeshLod], frame: &ContributionFrame, continued: bool) {
    select_all(meshes, lods, frame, Enabled);
    for mesh in meshes {
        mesh.history.set(mesh.history_valid(continued));
    }
    for lod in lods {
        accept(meshes, levels(lod));
    }
}

#[test]
fn off_camera_static_history_survives_frustum_exit_and_reentry() {
    let (meshes, lods) = scene();
    let ahead = frame(Vec3::ZERO, Vec3::NEG_Z, EXTENT);
    let behind = frame(Vec3::ZERO, Vec3::Z, EXTENT);
    submit(&meshes, &lods, &behind, false);
    assert!(meshes[1].visible.get() && meshes[3].visible.get());
    // Leave the frustum, then come back: no level swapped, so history stays valid throughout.
    submit(&meshes, &lods, &ahead, true);
    assert!(!meshes[1].visible.get() && !meshes[3].visible.get());
    assert!(meshes[1].history.get() && meshes[3].history.get());
    submit(&meshes, &lods, &behind, true);
    assert!(meshes[1].visible.get() && meshes[3].visible.get());
    assert!(meshes[1].history.get() && meshes[3].history.get());
    let mut samples = Vec::new();
    report_all(&meshes, &lods, &mut samples);
    assert!(samples[0].visible && samples[0].history_valid && samples[0].triangles == 12);
}

#[test]
fn off_camera_static_multi_level_history_resets_only_on_a_level_swap() {
    let meshes: Vec<_> = [Some(0), Some(1)]
        .into_iter()
        .map(|level| placed(level, Vec3::new(0.0, 0.0, -20.0)))
        .collect();
    let lods = vec![MeshLod {
        levels: vec![(0, 0.0), (1, 0.05)],
        min: [-0.5, -0.5, -20.5],
        max: [0.5, 0.5, -19.5],
        pixel_error: 1.0,
    }];
    let near = frame(Vec3::ZERO, Vec3::NEG_Z, EXTENT);
    let near_away = frame(Vec3::ZERO, Vec3::Z, EXTENT);
    let far = frame(
        Vec3::new(0.0, 0.0, 200.0),
        Vec3::new(0.0, 0.0, 400.0),
        EXTENT,
    );
    let far_facing = frame(Vec3::new(0.0, 0.0, 200.0), Vec3::ZERO, EXTENT);
    submit(&meshes, &lods, &near, false);
    assert!(meshes[0].visible.get());
    // Turning away keeps the finest level selected, so turning back keeps its history.
    submit(&meshes, &lods, &near_away, true);
    submit(&meshes, &lods, &near, true);
    assert!(meshes[0].visible.get() && meshes[0].history.get());
    // Moving far while facing away swaps to the coarse level off camera; facing it again draws
    // the coarse level, whose history is valid because it was already selected.
    submit(&meshes, &lods, &far, true);
    assert!(meshes[1].selected.get() && !meshes[1].visible.get());
    assert!(!meshes[1].history.get(), "the swap frame has no history");
    submit(&meshes, &lods, &far_facing, true);
    assert!(meshes[1].visible.get() && meshes[1].history.get());
    assert!(!meshes[1].auxiliary && meshes[0].auxiliary);
}

#[test]
fn single_level_lod_scenes_keep_secondary_mirror_culling() {
    let indirect = Some(wgpu::DownlevelFlags::INDIRECT_EXECUTION);
    assert!(crate::draw::culls_secondary_views(indirect, 1));
    assert!(!crate::draw::culls_secondary_views(indirect, 0));
    assert!(!crate::draw::culls_secondary_views(None, 1));
}
