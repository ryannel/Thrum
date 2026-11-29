//! A retained horizon height layer equals a fresh drawing, and each changed input draws again.

use super::*;
use crate::synthetic::{
    FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticLight, SyntheticMeshChoice,
    SyntheticMeshes, SyntheticScene, tests::support::sun_depth_differences,
};

const GENERATION: u64 = 31;

fn box_at(slot: u32, centre: Vec3) -> InstanceRecord {
    let mut instance = InstanceRecord::identity(slot, 0);
    instance.current =
        Mat4::from_scale_rotation_translation(Vec3::splat(4.0), glam::Quat::IDENTITY, centre)
            .to_cols_array_2d();
    instance.previous = instance.current;
    instance
}

/// Three grounded boxes and one aloft box, viewed from above the origin.
fn scene() -> SyntheticScene {
    let mut scene = SyntheticScene::grid(4).unwrap();
    scene.view = SyntheticView::perspective(
        [0.0, 30.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        4000.0,
    )
    .unwrap();
    scene.sun_shadows = true;
    for (slot, centre) in [
        [-200.0, 2.0, -300.0],
        [150.0, 6.0, -900.0],
        [0.0, 3.0, 400.0],
        [40.0, 80.0, -60.0],
    ]
    .into_iter()
    .enumerate()
    {
        scene.instances[slot] = box_at(u32::try_from(slot).unwrap(), Vec3::from_array(centre));
    }
    let mesh = || {
        let mut geometry = layout::Geometry::default();
        geometry.box_at(Vec3::ZERO, Vec3::splat(2.0));
        geometry.mesh()
    };
    let mut slots = vec![SyntheticMeshChoice::Mesh(0); 4];
    slots[3] = SyntheticMeshChoice::Mesh(1);
    scene.meshes = Some(std::sync::Arc::new(SyntheticMeshes {
        meshes: vec![mesh(), mesh()],
        updates: None,
        slots,
    }));
    scene.aloft_mesh_rows = vec![1];
    scene
}

fn light() -> SyntheticLight {
    SyntheticLight {
        direction_to_light: Vec3::new(0.4, 0.8, 0.2).normalize().to_array(),
        irradiance: [1.0; 3],
    }
}

fn prepare(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &SyntheticScene,
) -> PreparedSynthetic {
    pollster::block_on(PreparedSynthetic::prepare_with_light(
        device,
        queue,
        GENERATION,
        scene,
        light(),
    ))
    .unwrap()
}

/// The frame path's view, Sun fit and presentation alpha for `scene`.
fn update(
    queue: &wgpu::Queue,
    prepared: &mut PreparedSynthetic,
    target: &mut OffscreenTarget,
    scene: &SyntheticScene,
    alpha: f32,
) {
    prepared
        .update_frame(
            queue,
            target,
            scene,
            FrameLighting::Diagnostic(light()),
            alpha,
        )
        .unwrap();
}

/// Record one frame into `target`; whether it drew the height layer. `submit`
/// false discards the encoder, as a failed recording does.
fn frame(
    queue: &wgpu::Queue,
    device: &wgpu::Device,
    prepared: &mut PreparedSynthetic,
    target: &OffscreenTarget,
    submit: bool,
) -> bool {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    prepared
        .encode(&mut encoder, GENERATION, target, None)
        .unwrap();
    let drew = prepared
        .shadow
        .as_ref()
        .unwrap()
        .lock_height()
        .pending
        .is_some();
    if submit {
        queue.submit([encoder.finish()]);
        prepared.commit_frame();
    }
    drew
}

fn assert_same_maps(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &mut PreparedSynthetic,
    retained: &OffscreenTarget,
) {
    let fresh = OffscreenTarget::new(device, prepared, 64, 64).unwrap();
    assert!(
        frame(queue, device, prepared, &fresh, true),
        "a new target draws"
    );
    let differences = sun_depth_differences(device, queue, retained, &fresh);
    assert!(
        differences.iter().all(|&count| count == 0),
        "retained and fresh Sun maps differ per layer: {differences:?}"
    );
}

#[test]
fn a_retained_height_layer_matches_a_fresh_drawing_until_its_inputs_change() {
    let Some((device, queue)) = observer::device("retained horizon height layer", None) else {
        return;
    };
    let mut scene = scene();
    let mut prepared = prepare(&device, &queue, &scene);
    let mut target = OffscreenTarget::new(&device, &prepared, 64, 64).unwrap();
    update(&queue, &mut prepared, &mut target, &scene, 1.0);
    assert!(
        frame(&queue, &device, &mut prepared, &target, true),
        "first frame draws"
    );
    assert!(
        !frame(&queue, &device, &mut prepared, &target, true),
        "unchanged inputs retain"
    );

    // An aloft caster is outside the layer: moving it keeps the retained layer.
    scene.instances[3] = box_at(3, Vec3::new(45.0, 82.0, -60.0));
    prepared
        .upload_instances(&queue, &scene.instances, &[3])
        .unwrap();
    assert!(
        !frame(&queue, &device, &mut prepared, &target, true),
        "aloft motion retains"
    );
    assert_same_maps(&device, &queue, &mut prepared, &target);

    // A grounded caster's move draws again, and the new layer matches.
    scene.instances[1] = box_at(1, Vec3::new(260.0, 6.0, -700.0));
    prepared
        .upload_instances(&queue, &scene.instances, &[1])
        .unwrap();
    assert!(
        frame(&queue, &device, &mut prepared, &target, true),
        "grounded motion draws"
    );
    assert!(!frame(&queue, &device, &mut prepared, &target, true));
    assert_same_maps(&device, &queue, &mut prepared, &target);

    // A grounded caster still interpolating reads the presentation alpha.
    let mut moving = box_at(2, Vec3::new(10.0, 3.0, 400.0));
    moving.previous = scene.instances[2].current;
    scene.instances[2] = moving;
    prepared
        .upload_instances(&queue, &scene.instances, &[2])
        .unwrap();
    assert!(prepared.instance_upload.height_casters().1);
    assert!(frame(&queue, &device, &mut prepared, &target, true));
    update(&queue, &mut prepared, &mut target, &scene, 0.25);
    assert!(
        frame(&queue, &device, &mut prepared, &target, true),
        "a new alpha draws"
    );
    assert!(
        !frame(&queue, &device, &mut prepared, &target, true),
        "the same alpha retains"
    );
    assert_same_maps(&device, &queue, &mut prepared, &target);
}

#[test]
fn a_discarded_or_moved_recording_draws_the_height_layer_again() {
    let Some((device, queue)) = observer::device("discarded horizon height layer", None) else {
        return;
    };
    let mut scene = scene();
    let mut prepared = prepare(&device, &queue, &scene);
    let mut target = OffscreenTarget::new(&device, &prepared, 64, 64).unwrap();
    update(&queue, &mut prepared, &mut target, &scene, 1.0);
    assert!(frame(&queue, &device, &mut prepared, &target, true));
    // The grounded change is encoded and discarded: the target still holds the
    // old layer, which no longer matches, so the next recording draws.
    scene.instances[0] = box_at(0, Vec3::new(-180.0, 2.0, -300.0));
    prepared
        .upload_instances(&queue, &scene.instances, &[0])
        .unwrap();
    assert!(frame(&queue, &device, &mut prepared, &target, false));
    assert!(frame(&queue, &device, &mut prepared, &target, true));
    assert!(!frame(&queue, &device, &mut prepared, &target, true));
    assert_same_maps(&device, &queue, &mut prepared, &target);

    // A camera move across a height texel snaps the projection: it draws again.
    let texel = 2.0 * HORIZON_RADIUS / SHADOW_HEIGHT_SIZE as f32;
    scene.view = SyntheticView::perspective(
        [texel * 1.5, 30.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        4000.0,
    )
    .unwrap();
    update(&queue, &mut prepared, &mut target, &scene, 1.0);
    assert!(
        frame(&queue, &device, &mut prepared, &target, true),
        "a snapped move draws"
    );
    assert!(!frame(&queue, &device, &mut prepared, &target, true));
    assert_same_maps(&device, &queue, &mut prepared, &target);
}
