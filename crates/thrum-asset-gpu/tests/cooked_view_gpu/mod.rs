//! Actual resident cooked meshlets in a requested slot and an ordinary main view.
mod foliage_casters;
mod foliage_material;
mod material_occlusion;
mod material_reload;
mod model_instances;
mod model_materials;
mod support;
mod tier_dissolve;
mod translucent_closure;
mod two_sided;
mod two_sided_trace;

use support::{Arm, Fixture, Witness};
use thrum_asset_gpu::{CookedDrawPath, RigidCulling};
use thrum_render::{
    capabilities::DeviceCapabilities,
    contribution::{SecondaryViewRequest, ViewAir, ViewClipPlane},
};

fn open() -> Option<(wgpu::Device, wgpu::Queue, DeviceCapabilities)> {
    let thrum_test_support::Opened {
        gpu, device, queue, ..
    } = thrum_test_support::open(
        "cooked secondary view",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )?;
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    Some((device, queue, caps))
}

#[test]
fn a_cooked_view_matches_the_ordinary_camera_drawn_indirectly() {
    let Some((device, queue, caps)) = open() else {
        return;
    };
    prove_path(&device, &queue, &caps, CookedDrawPath::Indirect);
}

#[test]
fn a_cooked_view_matches_the_ordinary_camera_drawn_directly() {
    let Some((device, queue, caps)) = open() else {
        return;
    };
    let caps = caps.without_indirect_execution();
    prove_path(&device, &queue, &caps, CookedDrawPath::Direct);
}

#[test]
fn foliage_keeps_both_faces_lit_through_edge_on() {
    let Some((_, queue, caps)) = open() else {
        return;
    };
    two_sided::both_faces_stay_lit_through_edge_on(&caps, &queue);
}

fn prove_path(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    caps: &DeviceCapabilities,
    path: CookedDrawPath,
) {
    let fixture = Fixture {
        caps,
        device,
        queue,
    };
    let camera = support::camera([0.4, 1.7, 5.0], [0.0, 0.75, 0.0]);
    let main = support::camera([0.4, 3.7, 5.0], [2.0, 3.7, 8.0]);
    for cascades in [0, 1, 2] {
        let requested = SecondaryViewRequest::new(&camera, [32, 32], None, ViewAir::Camera)
            .expect("request")
            .with_shadows(cascades, 128.0)
            .expect("profile");
        let expected = fixture.draw(
            &camera
                .with_sun_shadow_profile(cascades, 128.0)
                .expect("profile"),
            32,
            Witness::Main,
        );
        let control = fixture.draw_arm(&main, 64, Witness::View(Box::new(requested)), UNCULLED);
        let actual = fixture.draw(&main, 64, Witness::View(Box::new(requested)));
        // The main view faces away: no main-view draw or cull, the same mirror pixels.
        assert_eq!(actual.rigid, [0, 4]);
        assert_eq!((actual.main_draws, actual.main_culls), (0, 0));
        assert_eq!(control.rigid, [4, 0]);
        assert_eq!(
            control.main_culls,
            if path == CookedDrawPath::Indirect {
                4
            } else {
                0
            }
        );
        assert_eq!(control.pixels, actual.pixels, "{cascades} cascades");
        assert_eq!(actual.path, path);
        assert_eq!(expected.path, path);
        assert_eq!(actual.secondary, [(0, path)]);
        assert_eq!(expected.secondary, []);
        compare(&expected.pixels, &actual.pixels);
    }
    off_camera_casters_shade_the_view(&fixture, path);
    let clip = ViewClipPlane::new([0.0, 1.0, 0.0, -50.0]).expect("plane");
    let clipped =
        SecondaryViewRequest::new(&camera, [32, 32], Some(clip), ViewAir::Camera).expect("clip");
    let empty = fixture.draw(&main, 64, Witness::View(Box::new(clipped)));
    assert!(empty.pixels.iter().all(|pixel| pixel[4] == 0.0));
    let request =
        SecondaryViewRequest::new(&camera, [32, 32], None, ViewAir::Camera).expect("request");
    let too_small = fixture.draw(
        &main,
        64,
        Witness::View(Box::new(request.with_least_pixels(128.0).expect("size"))),
    );
    assert_eq!(
        too_small.pixels.iter().all(|pixel| pixel[4] == 0.0),
        path == CookedDrawPath::Indirect
    );
    let no_slot = fixture.draw(&camera, 32, Witness::Main);
    let idle = fixture.draw(&camera, 32, Witness::Idle);
    assert_eq!(no_slot.pixels, idle.pixels);
    assert_eq!(idle.secondary, []);
    assert_eq!(
        no_slot.attachment_pipelines,
        no_slot
            .attachment_pipelines
            .map(|_| if path == CookedDrawPath::Indirect {
                4
            } else {
                3
            }),
        "ordinary mesh and shadow, the readback observer and the indirect-only meshlet cull",
    );
    let away =
        SecondaryViewRequest::new(&main, [32, 32], None, ViewAir::Camera).expect("away view");
    let away = fixture.draw(&main, 64, Witness::View(Box::new(away)));
    assert!(
        away.pixels.iter().all(|pixel| pixel[4] == 0.0),
        "secondary frustum faces away"
    );
}

const UNCULLED: Arm = Arm {
    culling: RigidCulling::Bypassed,
    overhead: false,
};

/// A rock above the camera on the Sun side shades the lit face of the visible one, while the
/// main view culls it and the two rocks to the sides.
#[expect(
    clippy::print_stderr,
    reason = "report the shaded pixel count in evidence"
)]
fn off_camera_casters_shade_the_view(fixture: &Fixture<'_>, path: CookedDrawPath) {
    let view = support::camera([0.0, 1.2, 3.0], [0.0, 0.2, 0.0])
        .with_sun_shadow_profile(1, 128.0)
        .expect("profile");
    let overhead = Arm {
        overhead: true,
        ..Arm::default()
    };
    let culled = fixture.draw_arm(&view, 64, Witness::Main, overhead);
    let control = fixture.draw_arm(
        &view,
        64,
        Witness::Main,
        Arm {
            overhead: true,
            ..UNCULLED
        },
    );
    let open = fixture.draw(&view, 64, Witness::Main);
    // The overhead caster is culled with whichever side rocks miss the view.
    let [drawn, missed] = open.rigid;
    assert_eq!(culled.rigid, [drawn, missed + 1]);
    assert_eq!(control.rigid, [5, 0]);
    assert!(drawn >= 1);
    assert_eq!(
        culled.main_culls,
        if path == CookedDrawPath::Indirect {
            drawn
        } else {
            0
        }
    );
    assert_eq!(culled.pixels, control.pixels, "culled casters still shade");
    let shaded = culled
        .pixels
        .iter()
        .zip(&open.pixels)
        .filter(|(with, without)| with[4] > 0.0 && with[..3] != without[..3])
        .count();
    eprintln!("{path:?}: {shaded} pixels shaded by the off-camera caster");
    assert!(
        shaded > 20,
        "the off-camera caster's shadow reaches the view"
    );
}

#[expect(
    clippy::print_stderr,
    reason = "report both stored-format maxima in evidence"
)]
fn compare(expected: &[[f32; 8]], actual: &[[f32; 8]]) {
    let mut covered = 0;
    let mut maximum = [0, 0];
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        assert_eq!(actual[3] > 0.0, expected[4] > 0.0, "coverage {index}");
        if expected[4] == 0.0 {
            continue;
        }
        covered += 1;
        for c in 0..3 {
            let steps = half::f16::from_f32(expected[c])
                .to_bits()
                .abs_diff(half::f16::from_f32(actual[c]).to_bits());
            maximum[0] = maximum[0].max(u32::from(steps));
            assert!(
                steps <= 1,
                "pixel {index} channel {c}: {} vs {}",
                expected[c],
                actual[c]
            );
        }
        let steps = expected[4].to_bits().abs_diff(actual[4].to_bits());
        maximum[1] = maximum[1].max(steps);
        assert!(steps <= 1, "pixel {index} depth");
    }
    assert!(covered > 10);
    eprintln!("{covered} covered pixels, max colour/depth steps {maximum:?}");
}

mod maps_fallback;
