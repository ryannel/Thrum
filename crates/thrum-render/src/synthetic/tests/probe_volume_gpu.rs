//! The probe volume on Metal, lit by rays that the hardware traces and by rays that a shader does:
//! the light it gives, how it follows a change, and what a cut, a jump, a new device, a discarded
//! picture and a failed preparation do to it.
use super::*;
use crate::atmosphere::AtmosphereFrame;
use crate::capabilities::{
    AmbientOcclusionMethod::ScreenSpace, AmbientOcclusionRequest, DeviceProfile,
    GlobalIlluminationFallback, GlobalIlluminationMethod, GlobalIlluminationRequest, RayProvider,
    RayStructureSelection,
};
use glam::{Mat3, Mat4, Vec3};

pub(super) const EXTENT: u32 = 128;
const RADIUS: f32 = 2.0;
const SETTLE_FRAMES: u32 = 24;
const SUN_FOLLOW_FRAMES: u32 = 32;
/// Fixed display gain calibrated for 100,000 lux noon sunlight so all indirect
/// comparisons (open ground, closed box, doorway, roof underside, horizon Sun)
/// share one linear exposure scale without auto-exposure masking changes.
const TEST_EXPOSURE: f32 = 1.0 / 25_000.0;

const WHITE: [f32; 4] = [0.85, 0.85, 0.85, 1.0];
const BLACK: [f32; 4] = [0.03, 0.03, 0.03, 1.0];
const RED: [f32; 4] = [0.82, 0.10, 0.08, 1.0];
const GREY: [f32; 4] = [0.252, 0.252, 0.252, 1.0];

pub(super) fn cube(slot: u32, material: u32, center: Vec3, half: Vec3) -> InstanceRecord {
    let mut record = InstanceRecord::identity(slot, material);
    for axis in 0..3 {
        record.current[axis][axis] = half[axis];
        record.normal[axis][axis] = half[axis].recip();
    }
    record.current[3][..3].copy_from_slice(&center.to_array());
    record.previous = record.current;
    record
}

pub(super) fn sky_light(sun_dir: Vec3, eye_y: f32) -> FrameLighting {
    FrameLighting::Atmosphere(
        AtmosphereFrame::new(
            sun_dir.normalize().to_array(),
            100_000.0,
            [1.0; 3],
            eye_y,
            1,
        )
        .expect("valid atmosphere frame"),
    )
}

fn noon_sun() -> Vec3 {
    Vec3::new(0.25, 0.94, 0.22).normalize()
}

fn horizon_sun() -> Vec3 {
    Vec3::new(0.99, 0.04, 0.12).normalize()
}

fn ray_device(gpu: &thrum_test_support::Gpu, generation: u64) -> crate::test_device::Opened {
    use crate::capabilities::{DeviceRecipe, HardwareRequest};
    let hardware = HardwareRequest::parse("ray-query").unwrap();
    let opened = pollster::block_on(
        DeviceRecipe {
            profile: DeviceProfile::Portable,
            generation,
            hardware: &hardware,
            ..DeviceRecipe::default()
        }
        .open_admitted(&gpu.instance, &gpu.adapter),
    )
    .unwrap();
    crate::test_device::Opened {
        gpu: gpu.fresh_adapter(),
        device: opened.device,
        queue: opened.queue,
        capabilities: opened
            .capabilities
            .with_recipe_override("apple-tile")
            .unwrap(),
    }
}

pub(super) fn portable_device(test: &str) -> Option<crate::test_device::Opened> {
    crate::test_device::open(
        test,
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &support::NO_FEATURES,
    )
}

/// A device whose hardware traces the probes' rays, where there is one, and one on which a shader
/// does.
pub(super) fn both_ways(test: &str) -> Vec<(RayProvider, crate::test_device::Opened)> {
    let Some(portable) = portable_device(test) else {
        return Vec::new();
    };
    let traces = ray_device(&portable.gpu, 10);
    let mut ways = Vec::new();
    if traces.capabilities.resolve_ray_structure(true) == RayStructureSelection::Enabled {
        ways.push((RayProvider::Hardware, traces));
    }
    ways.push((RayProvider::Compute, portable));
    ways
}

pub(super) struct Draw<'a> {
    gpu: &'a crate::test_device::Opened,
    pub(super) scene: SyntheticScene,
    pub(super) lighting: FrameLighting,
    prepared: PreparedSynthetic,
    target: OffscreenTarget,
    readback: PixelReadback,
}

impl<'a> Draw<'a> {
    pub(super) fn new(
        gpu: &'a crate::test_device::Opened,
        scene: SyntheticScene,
        lighting: FrameLighting,
    ) -> Self {
        Self::with_caps(gpu, &gpu.capabilities, scene, lighting)
    }

    fn with_caps(
        gpu: &'a crate::test_device::Opened,
        caps: &DeviceCapabilities,
        scene: SyntheticScene,
        lighting: FrameLighting,
    ) -> Self {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
            caps,
            &gpu.queue,
            &scene,
            lighting,
            TEST_EXPOSURE,
        ))
        .expect("prepare probe scene");
        let target = OffscreenTarget::with_capture_source(
            &gpu.device,
            &prepared,
            EXTENT,
            EXTENT,
            CaptureSource::Sdr,
        )
        .expect("offscreen target");
        let readback = target.readback(&gpu.device);
        Self {
            gpu,
            scene,
            lighting,
            prepared,
            target,
            readback,
        }
    }

    /// The same scene, once it is known what traces its probes' rays.
    pub(super) fn lit_by(self, provider: RayProvider) -> Self {
        let selection = self.prepared.global_illumination_selection();
        assert_eq!(selection.ray_provider, Some(provider), "{selection:?}");
        self
    }

    /// Where the middle of a box is from the next picture on, which it reaches in one tick.
    pub(super) fn go(&mut self, slot: u32, middle: Vec3) {
        let row = &mut self.scene.instances[slot as usize];
        row.previous = row.current;
        row.current[3][..3].copy_from_slice(&middle.to_array());
        self.prepared
            .upload_instances(&self.gpu.queue, &self.scene.instances, &[slot])
            .expect("a box moves");
    }

    pub(super) fn frame(&mut self, capture: bool) -> Vec<u8> {
        let generation = self.prepared.capabilities().generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                self.lighting,
                TEST_EXPOSURE,
            )
            .expect("update_frame");
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if capture {
            self.prepared
                .encode_with_readback(
                    &mut encoder,
                    generation,
                    &self.target,
                    None,
                    &mut self.readback,
                )
                .expect("encode_with_readback");
        } else {
            self.prepared
                .encode(&mut encoder, generation, &self.target, None)
                .expect("encode");
        }
        let index = self.gpu.queue.submit([encoder.finish()]);
        self.prepared.commit_frame();
        if !capture {
            return Vec::new();
        }
        self.gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .expect("poll Metal");
        self.readback.try_collect(generation).unwrap().unwrap()
    }

    /// Run `update_frame` and encode without submitting or calling `commit_frame` (discarded frame).
    fn discard_frame(&mut self) {
        let generation = self.prepared.capabilities().generation();
        self.prepared
            .update_frame(
                &self.gpu.queue,
                &mut self.target,
                &self.scene,
                self.lighting,
                TEST_EXPOSURE,
            )
            .expect("update_frame discarded");
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.prepared
            .encode(&mut encoder, generation, &self.target, None)
            .expect("encode discarded");
        drop(encoder);
    }

    pub(super) fn settle(&mut self, frames: u32) -> Vec<u8> {
        for _ in 0..frames {
            self.frame(false);
        }
        self.frame(true)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projects inside the draw"
)]
pub(super) fn rgb(view: &SyntheticView, bytes: &[u8], point: Vec3) -> [u8; 3] {
    let clip = Mat4::from_cols_array_2d(&view.view_proj_columns()) * point.extend(1.0);
    let x = (((0.5 + 0.5 * clip.x / clip.w) * EXTENT as f32) as usize).min(EXTENT as usize - 1);
    let y = (((0.5 - 0.5 * clip.y / clip.w) * EXTENT as f32) as usize).min(EXTENT as usize - 1);
    let at = (y * EXTENT as usize + x) * 4;
    [bytes[at], bytes[at + 1], bytes[at + 2]]
}

fn srgb_to_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn linear_lum([r, g, b]: [u8; 3]) -> f32 {
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

fn redness([r, g, _]: [u8; 3]) -> i32 {
    i32::from(r) - i32::from(g)
}

pub(super) fn base_scene(eye: [f32; 3], target: [f32; 3], probes: bool) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(1).unwrap();
    scene.view =
        SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.9, 1.0, 0.05, 80.0).unwrap();
    scene.sun_shadows = true;
    scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: RADIUS,
        preferred: ScreenSpace,
    };
    scene.global_illumination = if probes {
        GlobalIlluminationRequest::Probes { reach: RADIUS }
    } else {
        GlobalIlluminationRequest::Off
    };
    scene
}

/// 4m x 4m x 4m box centred on x=0, z=0, floor at y=0, ceiling at y=4.
/// When `doorway` is true, the +z wall has a 2m wide x 2.6m tall opening.
fn box_scene(doorway: bool, probes: bool) -> SyntheticScene {
    let eye = if doorway {
        [-1.3, 1.8, 0.8]
    } else {
        [-1.3, 1.8, 1.2]
    };
    let mut scene = base_scene(eye, [0.0, 0.0, -0.3], probes);
    scene.materials = vec![MaterialRecord {
        base_rgba: WHITE,
        ..Default::default()
    }];
    let mut instances = vec![
        // Floor (large enough to extend outside the doorway into the Sun)
        cube(0, 0, Vec3::new(0.0, -0.2, 2.0), Vec3::new(12.0, 0.2, 12.0)),
        // Roof at y = 4.0
        cube(1, 0, Vec3::new(0.0, 4.2, 0.0), Vec3::new(2.4, 0.2, 2.4)),
        // Left wall (x = -2)
        cube(2, 0, Vec3::new(-2.2, 2.0, 0.0), Vec3::new(0.2, 2.2, 2.4)),
        // Right wall (x = +2)
        cube(3, 0, Vec3::new(2.2, 2.0, 0.0), Vec3::new(0.2, 2.2, 2.4)),
        // Back wall (z = -2)
        cube(4, 0, Vec3::new(0.0, 2.0, -2.2), Vec3::new(2.4, 2.2, 0.2)),
    ];
    if doorway {
        // Front wall (z = +2) split into left jamb, right jamb, and lintel above y = 2.6
        instances.push(cube(
            5,
            0,
            Vec3::new(-1.6, 2.0, 2.2),
            Vec3::new(0.6, 2.2, 0.2),
        ));
        instances.push(cube(
            6,
            0,
            Vec3::new(1.6, 2.0, 2.2),
            Vec3::new(0.6, 2.2, 0.2),
        ));
        instances.push(cube(
            7,
            0,
            Vec3::new(0.0, 3.3, 2.2),
            Vec3::new(1.0, 0.7, 0.2),
        ));
    } else {
        // Solid front wall (z = +2)
        instances.push(cube(
            5,
            0,
            Vec3::new(0.0, 2.0, 2.2),
            Vec3::new(2.4, 2.2, 0.2),
        ));
    }
    scene.instances = instances;
    scene
}

/// A white room without a lamp, closed by walls of 15 cm, on which a game may open at noon. It is
/// exposed as for the light of a lamp.
pub(super) fn closed_white_room() -> SyntheticScene {
    let mut scene = base_scene([2.3, 1.6, 2.2], [-0.6, 1.0, -1.4], true);
    scene.view = scene.view.with_exposure(1.0 / 800.0).unwrap();
    scene.materials = vec![MaterialRecord {
        base_rgba: [0.75, 0.73, 0.7, 1.0],
        ..Default::default()
    }];
    scene.instances = [
        ([0.0, -0.5, 0.0], [40.0, 0.5, 40.0]),
        ([0.0, 2.775, 0.0], [3.0, 0.075, 3.0]),
        ([0.0, 1.35, -2.9], [3.0, 1.35, 0.075]),
        ([0.0, 1.35, 2.9], [3.0, 1.35, 0.075]),
        ([-2.9, 1.35, 0.0], [0.075, 1.35, 3.0]),
        ([2.9, 1.35, 0.0], [0.075, 1.35, 3.0]),
    ]
    .into_iter()
    .zip(0..)
    .map(|((middle, half), slot)| cube(slot, 0, middle.into(), half.into()))
    .collect();
    scene
}

/// The room with a doorway, its roof and its other three walls each a single plane that faces out.
fn room_of_planes() -> SyntheticScene {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (normal, across) in [
        (Vec3::Y, Vec3::X),
        (Vec3::X, Vec3::Z),
        (Vec3::NEG_X, Vec3::NEG_Z),
        (Vec3::NEG_Z, Vec3::X),
    ] {
        let first = u32::try_from(vertices.len()).expect("few corners");
        for [u, v] in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]] {
            let position = normal + across * u + normal.cross(across) * v;
            vertices.push(SyntheticVertex {
                position: position.to_array(),
                normal: normal.to_array(),
                uv: [0.0; 2],
                tangent: across.extend(1.0).to_array(),
            });
        }
        indices.extend([0, 1, 2, 2, 1, 3].map(|corner| first + corner));
    }
    let mut scene = box_scene(true, true);
    // The first row is the floor, and the last three the wall with the doorway.
    scene.instances.drain(1..5);
    let walls = scene.instances.len();
    for (slot, row) in (0..).zip(&mut scene.instances) {
        row.ids[0] = slot;
    }
    let slot = u32::try_from(walls).expect("few rows");
    scene
        .instances
        .push(cube(slot, 0, Vec3::new(0.0, 2.0, 0.0), Vec3::splat(2.0)));
    let mut slots = vec![SyntheticMeshChoice::Cube; walls];
    slots.push(SyntheticMeshChoice::Mesh(0));
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![SyntheticMesh { vertices, indices }],
        slots,
        updates: None,
    }));
    scene
}

/// Light a room bounces for itself: there in the first picture, followed within a second when a door
/// opens, the same whether its walls are solid or single planes, and the same whether the hardware
/// or a shader traces its rays.
#[test]
fn a_room_is_lit_at_once_follows_its_door_and_may_be_made_of_planes_gpu() {
    let ways = both_ways("a room, its door and its planes");
    let settled: Vec<_> = (ways.iter())
        .map(|(provider, gpu)| lit_by_its_door(*provider, gpu))
        .collect();
    if let [hardware, shader] = settled[..] {
        for (hardware, shader) in hardware.into_iter().zip(shader) {
            let share = shader / hardware;
            assert!((0.9..1.1).contains(&share), "a shader gives {share:.2}");
        }
    }
}

/// A picture is lit by what the probes found for it, and not by what they found for the one before: a door
/// that opens lights its room in the picture that shows it open.
fn probes_come_before_the_surfaces_they_light(target: &OffscreenTarget) {
    for capture in [false, true] {
        let plan = target.graph(capture).plan();
        let names: Vec<_> = plan
            .pass_bindings()
            .map(|(_, pass)| pass.name.to_string())
            .collect();
        let opaque = names
            .iter()
            .position(|name| name == "synthetic forward opaque");
        let probes = names
            .iter()
            .rposition(|name| name.starts_with("probe volume"));
        assert!(probes.is_some() && probes < opaque, "{names:?}");
    }
}

/// The light on the floor by the open door and at the back of the room.
fn lit_by_its_door(provider: RayProvider, gpu: &crate::test_device::Opened) -> [f32; 2] {
    let sun = sky_light(Vec3::new(0.15, 0.55, -0.82), 1.8);
    let floor = |draw: &Draw<'_>, bytes: &[u8]| {
        [1.2, -0.6].map(|z| linear_lum(rgb(&draw.scene.view, bytes, Vec3::new(0.0, 0.0, z))))
    };
    let mut open = Draw::new(gpu, box_scene(true, true), sun).lit_by(provider);
    probes_come_before_the_surfaces_they_light(&open.target);
    let first = open.frame(true);
    let first = floor(&open, &first);
    let settled = open.settle(48);
    let settled = floor(&open, &settled);

    let mut door = box_scene(true, true);
    let mut leaf = cube(8, 0, Vec3::new(0.0, 1.3, 2.2), Vec3::new(1.0, 1.3, 0.1));
    door.instances.push(leaf);
    let mut door = Draw::new(gpu, door, sun);
    let shut = door.settle(SETTLE_FRAMES);
    let shut = floor(&door, &shut);
    // It jars in its frame, the one thing that moves, and is taken off its hinges.
    leaf.current[3][2] += 0.01;
    leaf.previous = leaf.current;
    for gone in [false, true] {
        if gone {
            leaf.deactivate();
        }
        door.scene.instances[8] = leaf;
        door.prepared
            .upload_instances(&gpu.queue, &door.scene.instances, &[8])
            .expect("the door as it is now");
        door.frame(false);
    }
    let opened = door.settle(60);
    let opened = floor(&door, &opened);

    let mut planes = Draw::new(gpu, room_of_planes(), sun);
    let planes_bytes = planes.settle(SETTLE_FRAMES);
    let planes = floor(&planes, &planes_bytes);
    println!(
        "{provider:?}: floor by the door and at the back: first {first:.4?}, settled {settled:.4?}, shut {shut:.4?}, a second after opening {opened:.4?}, planes {planes:.4?}"
    );
    for at in 0..2 {
        assert!(shut[at] < settled[at] * 0.2, "a shut room is dark");
        // White walls pass light on many times, so this room is a slow one: its back is at a third in
        // a second, and its first picture has the light of four bounces. Light that finds its way
        // through a wall of no thickness may add to the last.
        for (what, light, least, most) in [
            ("first", first, 0.75, 1.25),
            ("opened", opened, 0.3, 1.25),
            ("planes", planes, 0.8, 1.7),
        ] {
            let share = light[at] / settled[at];
            assert!((least..most).contains(&share), "{what} at {at}: {share:.2}");
        }
    }
    settled
}

/// A lamp just off a wall lights a small bright spot on it, and a lamp's own body is as small and as
/// bright. One ray in some hundred meets either, and no probe may take it for a change: a room where
/// nothing moves stays as it is.
#[test]
fn a_still_room_with_lamps_close_to_its_walls_never_flashes_gpu() {
    for (provider, gpu) in both_ways("a still room with lamps by its walls") {
        let lamp = |position, radius, candela| SyntheticPointLight {
            position,
            radius,
            candela: [candela; 3],
            ..SyntheticPointLight::DARK
        };
        let two = [[-1.0, 1.8, -2.9], [3.9, 1.8, 0.5]].map(|at| lamp(at, 8.0, 20_000.0));
        // A flash takes far longer to die away than the four pictures from one reading to the next.
        stays_still(provider, &gpu, two.to_vec(), 120);
        // More of them than light what a ray meets, and each has a body.
        let under_the_ceiling = (0..35_u8).map(|nth| {
            let [x, z] = [nth % 7, nth / 7].map(f32::from);
            SyntheticPointLight {
                body: Mat3::from_diagonal(Vec3::splat(0.04)).to_cols_array_2d(),
                ..lamp([1.2 * x - 3.6, 2.6, 1.3 * z - 2.6], 3.0, 600.0)
            }
        });
        stays_still(provider, &gpu, under_the_ceiling.collect(), 50);
    }
}

fn stays_still(
    provider: RayProvider,
    gpu: &crate::test_device::Opened,
    lamps: Vec<SyntheticPointLight>,
    readings: u32,
) {
    // Eight metres by six, and 2.7 m high.
    let mut scene = base_scene([-3.2, 1.7, 2.6], [1.0, 1.2, -1.5], true);
    // Neither has a part in this, and hundreds of pictures have to be quick.
    scene.sun_shadows = false;
    scene.ambient_occlusion = AmbientOcclusionRequest::Off;
    let grey = MaterialRecord {
        base_rgba: [0.5, 0.5, 0.5, 1.0],
        ..Default::default()
    };
    // A body gives the lamp's light evenly from its six faces, and shows a quarter of them.
    let shine = lamps[0].candela[0] / (6.0 * 0.08 * 0.08 / 4.0);
    let shining = MaterialRecord {
        emissive_cutoff: [shine, shine, shine, 0.0],
        flags: [MaterialRecord::LAMP, 0, 0, 0],
        ..grey
    };
    scene.materials = vec![grey, shining];
    let bodies = lamps.iter().filter(|lamp| lamp.body != [[0.0; 3]; 3]);
    let bodies = bodies.map(|lamp| (lamp.position, [0.04; 3], 1));
    scene.instances = [
        ([0.0, -0.1, 0.0], [4.4, 0.1, 3.4]),
        ([0.0, 2.8, 0.0], [4.4, 0.1, 3.4]),
        ([0.0, 1.35, -3.1], [4.2, 1.35, 0.1]),
        ([0.0, 1.35, 3.1], [4.2, 1.35, 0.1]),
        ([-4.1, 1.35, 0.0], [0.1, 1.35, 3.0]),
        ([4.1, 1.35, 0.0], [0.1, 1.35, 3.0]),
    ]
    .into_iter()
    .map(|(middle, half)| (middle, half, 0))
    .chain(bodies)
    .zip(0..)
    .map(|((middle, half, material), slot)| cube(slot, material, middle.into(), half.into()))
    .collect();
    scene.local_lights = lamps;
    let mut room =
        Draw::new(gpu, scene, sky_light(Vec3::new(0.3, -0.9, 0.2), 1.7)).lit_by(provider);
    assert!(room.prepared.probe_volume_stats().is_some());
    // The means of 16 by 16 parts of the picture, so that one pixel's edge does not count.
    let parts = |bytes: &[u8]| {
        let side = EXTENT as usize / 16;
        let mut parts = [0_u32; 256];
        for (pixel, rgba) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (pixel % EXTENT as usize, pixel / EXTENT as usize);
            parts[y / side * 16 + x / side] += u32::from(rgba[1]);
        }
        parts.map(|sum| sum as f32 / (side * side) as f32)
    };
    let mut before = parts(&room.settle(60));
    let brightest = before.iter().copied().fold(0.0, f32::max);
    assert!(brightest > 60.0, "the room is lit: {brightest}");
    let mut worst = 0.0_f32;
    for _ in 0..readings {
        let now = parts(&room.settle(3));
        worst = now.iter().zip(before).fold(worst, |worst, (now, before)| {
            worst.max((now - before).abs())
        });
        before = now;
    }
    println!("{provider:?}: the largest step of a part between two readings: {worst:.2}");
    assert!(worst < 4.0, "a part jumped by {worst}");
}

/// A shed with crates stacked by its back wall. Over the crates there is a place where every probe of
/// the innermost grid is just out of the wall's sight, and one of those stands in the dark behind it.
fn shed_scene() -> SyntheticScene {
    // Seen from far off, so that the wall is near the edge of the innermost grid.
    let eye = [6.99, 2.4, 9.0];
    let mut scene = base_scene(eye, [3.0, 1.7, -4.85], true);
    scene.view =
        SyntheticView::perspective(eye, [3.0, 1.7, -4.85], [0.0, 1.0, 0.0], 0.2, 1.0, 0.1, 80.0)
            .unwrap();
    let colours = [
        [0.21, 0.25, 0.09, 1.0],
        [0.32, 0.19, 0.1, 1.0],
        [0.15, 0.08, 0.04, 1.0],
        [0.32, 0.3, 0.25, 1.0],
        [0.33, 0.17, 0.06, 1.0],
    ];
    scene.materials = colours
        .map(|base_rgba| MaterialRecord {
            base_rgba,
            ..Default::default()
        })
        .to_vec();
    scene.instances = [
        // The ground, the roof, the back wall and a garden wall behind it, and three crates.
        ([3.0, -0.2, 0.0], [14.0, 0.2, 14.0], 0),
        ([3.5, 2.37, -3.2], [2.3, 0.07, 1.8], 1),
        ([3.5, 1.15, -4.9], [2.0, 1.15, 0.05], 2),
        ([0.0, 1.3, -6.0], [8.0, 1.3, 0.2], 3),
        ([2.6, 0.4, -3.9], [0.4; 3], 4),
        ([3.5, 0.4, -3.8], [0.4; 3], 4),
        ([3.0, 1.15, -3.9], [0.35; 3], 4),
    ]
    .into_iter()
    .zip(0..)
    .map(|((middle, half, material), slot)| cube(slot, material, middle.into(), half.into()))
    .collect();
    scene
}

/// A wall over crates is lit by the air before it, not by the dark behind it.
#[test]
fn a_wall_over_stacked_crates_has_no_black_wedge_gpu() {
    for (provider, gpu) in both_ways("a wall over crates") {
        let mut shed = Draw::new(
            &gpu,
            shed_scene(),
            sky_light(Vec3::new(0.47, 0.79, 0.4), 1.9),
        )
        .lit_by(provider);
        let bytes = shed.settle(SETTLE_FRAMES);
        let mut lights: Vec<f32> = (0_u8..=12)
            .flat_map(|x| (0_u8..=3).map(move |y| (f32::from(x), f32::from(y))))
            .map(|(x, y)| Vec3::new(2.4 + 0.2 * x, 1.65 + 0.15 * y, -4.85))
            .map(|at| linear_lum(rgb(&shed.scene.view, &bytes, at)))
            .collect();
        lights.sort_by(f32::total_cmp);
        let (darkest, middle) = (lights[0], lights[lights.len() / 2]);
        println!(
            "{provider:?}: the wall over the crates: darkest {darkest:.4}, middle {middle:.4}"
        );
        assert!(darkest > middle * 0.5, "{darkest} of {middle}");
    }
}

/// Open ground with a white floor at y = 0 under open sky.
fn open_ground_scene(probes: bool) -> SyntheticScene {
    let mut scene = base_scene([-1.3, 1.8, 1.2], [0.0, 0.0, -0.3], probes);
    scene.materials = vec![MaterialRecord {
        base_rgba: WHITE,
        ..Default::default()
    }];
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, -0.2, 0.0),
        Vec3::new(12.0, 0.2, 12.0),
    )];
    scene
}

/// Off-screen sunlit wall behind the camera (+z = +1.8, facing -z) beside a shaded white floor.
/// A blocker high on -z shades the floor at (0, 0, -0.8) from direct Sun while leaving the
/// wall behind the camera brightly lit by the Sun coming from -z.
fn offscreen_wall_scene(wall_color: [f32; 4]) -> SyntheticScene {
    let mut scene = base_scene([0.0, 1.5, 0.2], [0.0, 0.0, -1.8], true);
    scene.materials = vec![
        MaterialRecord {
            base_rgba: WHITE,
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: wall_color,
            ..Default::default()
        },
    ];
    scene.instances = vec![
        // White floor
        cube(0, 0, Vec3::new(0.0, -0.2, 0.0), Vec3::new(10.0, 0.2, 10.0)),
        // Tall sunlit red/grey wall behind the camera at z = +1.6 (completely off screen!)
        cube(1, 1, Vec3::new(0.0, 2.5, 1.6), Vec3::new(6.0, 2.5, 0.2)),
        // Overhead awning shading the floor in front of the camera from direct Sun
        cube(2, 0, Vec3::new(0.0, 3.6, -2.0), Vec3::new(5.0, 0.2, 2.2)),
    ];
    scene
}

/// Roof at y = 3.0 above a sunlit floor (white vs black); camera looks up at the roof underside.
fn roof_underside_scene(floor_color: [f32; 4]) -> SyntheticScene {
    let mut scene = base_scene([0.0, 1.0, 3.2], [0.0, 3.0, 0.0], true);
    scene.materials = vec![
        MaterialRecord {
            base_rgba: WHITE,
            ..Default::default()
        },
        MaterialRecord {
            base_rgba: floor_color,
            ..Default::default()
        },
    ];
    scene.instances = vec![
        // Large sunlit floor at y = 0
        cube(0, 1, Vec3::new(0.0, -0.2, 0.0), Vec3::new(14.0, 0.2, 14.0)),
        // Roof slab at y = 3.0 (underside at y = 2.8)
        cube(1, 0, Vec3::new(0.0, 3.0, 0.0), Vec3::new(3.0, 0.2, 2.5)),
    ];
    scene
}

/// A wall 0.3 m thick standing on the innermost grid's probe centres, seen from its shaded side
/// under open sky.
fn thin_wall_scene() -> SyntheticScene {
    let mut scene = base_scene([0.0, 1.6, 6.5], [0.0, 1.5, 0.5], true);
    scene.materials = vec![MaterialRecord {
        base_rgba: WHITE,
        ..Default::default()
    }];
    scene.instances = vec![
        cube(0, 0, Vec3::new(0.0, -0.2, 0.0), Vec3::new(12.0, 0.2, 12.0)),
        cube(1, 0, Vec3::new(0.0, 1.5, 0.5), Vec3::new(5.0, 1.5, 0.15)),
    ];
    scene
}

/// Darkest over brightest of [`thin_wall_scene`]'s shaded face, along its middle.
fn thin_wall_evenness(view: &SyntheticView, bytes: &[u8]) -> f32 {
    let along = (-10_i8..=10).map(|step| Vec3::new(f32::from(step) * 0.25, 1.5, 0.65));
    let (dark, bright) = along
        .map(|point| linear_lum(rgb(view, bytes, point)))
        .fold((f32::MAX, 0.0_f32), |(dark, bright), lum| {
            (dark.min(lum), bright.max(lum))
        });
    dark / bright
}

/// A closed box is dark, a doorway is brighter than the back wall, a wall behind the camera tints
/// the floor, a roof takes the light of the ground under it, and a Sun that sets is followed.
pub(super) fn verify_volume() {
    for (provider, gpu) in both_ways("the light of the probe volume") {
        println!("the probes' rays traced by {provider:?}");
        a_closed_room_opens_dark(&gpu);
        lights_what_the_camera_sees(provider, &gpu);
        if provider == RayProvider::Hardware {
            without_probes_a_hit_takes_the_open_skys_light(&gpu);
        }
    }
}

/// A closed room is as dark in the very first picture as it stays. The daylight round it may not
/// get in with the probes' first rays: between white walls it takes a thousand pictures to go.
fn a_closed_room_opens_dark(gpu: &crate::test_device::Opened) {
    let mut dark = Draw::new(gpu, closed_white_room(), sky_light(noon_sun(), 1.8));
    let first = dark.frame(true);
    for place in [[-0.5, 0.0, -0.5], [-2.825, 1.0, -0.5], [1.0, 2.0, -2.825]] {
        let light = linear_lum(rgb(&dark.scene.view, &first, place.into()));
        println!("a closed white room at {place:?} in its first picture: {light:.4}");
        assert!(
            light < 0.01,
            "a closed room opens with daylight in it at {place:?}: {light:.4}"
        );
    }
}

fn lights_what_the_camera_sees(provider: RayProvider, gpu: &crate::test_device::Opened) {
    // 1. Open ground vs closed 4m box under noon Sun.
    let noon = sky_light(noon_sun(), 1.8);
    let mut open_draw = Draw::new(gpu, open_ground_scene(true), noon).lit_by(provider);
    let open_bytes = open_draw.settle(SETTLE_FRAMES);
    let open_rgb = rgb(&open_draw.scene.view, &open_bytes, Vec3::new(0.0, 0.0, 0.0));
    let open_lum = linear_lum(open_rgb);

    let mut closed_draw = Draw::new(gpu, box_scene(false, true), noon);
    let closed_bytes = closed_draw.settle(SETTLE_FRAMES);
    let closed_rgb = rgb(
        &closed_draw.scene.view,
        &closed_bytes,
        Vec3::new(0.0, 0.0, 0.0),
    );
    let closed_lum = linear_lum(closed_rgb);
    println!(
        "closed box vs open ground: open {open_rgb:?} (lum {open_lum:.4}), closed {closed_rgb:?} (lum {closed_lum:.4})"
    );
    assert!(
        closed_lum < open_lum / 200.0,
        "closed box centre lum {closed_lum:.4} must be under 1/200 of open ground {open_lum:.4}"
    );

    // 1b. Smooth metal wall inside the closed room vs under open sky (with ScreenSpace occlusion):
    // sky reflection must be dimmed by open_sky (< 1/20 of open sky).
    {
        let smooth_metal = MaterialRecord {
            base_rgba: WHITE,
            surface: [0.15, 1.0, 0.0, 0.0],
            ..Default::default()
        };
        let mut open_metal = open_ground_scene(true);
        open_metal.view = SyntheticView::perspective(
            [0.0, 1.6, 0.8],
            [0.0, 1.6, -2.0],
            [0.0, 1.0, 0.0],
            0.9,
            1.0,
            0.05,
            80.0,
        )
        .unwrap();
        open_metal.materials = vec![
            MaterialRecord {
                base_rgba: WHITE,
                ..Default::default()
            },
            smooth_metal,
        ];
        // Vertical smooth metal wall at z = -2.0 facing +z under open sky
        open_metal.instances.push(cube(
            1,
            1,
            Vec3::new(0.0, 2.0, -2.2),
            Vec3::new(2.4, 2.2, 0.2),
        ));
        let mut open_metal_draw = Draw::new(gpu, open_metal, noon);
        let open_metal_bytes = open_metal_draw.settle(SETTLE_FRAMES);
        let open_metal_rgb = rgb(
            &open_metal_draw.scene.view,
            &open_metal_bytes,
            Vec3::new(0.0, 1.6, -2.0),
        );
        let open_metal_lum = linear_lum(open_metal_rgb);

        let mut closed_metal = box_scene(false, true);
        closed_metal.view = SyntheticView::perspective(
            [0.0, 1.6, 0.8],
            [0.0, 1.6, -2.0],
            [0.0, 1.0, 0.0],
            0.9,
            1.0,
            0.05,
            80.0,
        )
        .unwrap();
        closed_metal.materials.push(smooth_metal);
        // Back wall (instance 4) becomes smooth metal inside the closed room
        closed_metal.instances[4] = cube(4, 1, Vec3::new(0.0, 2.0, -2.2), Vec3::new(2.4, 2.2, 0.2));
        let mut closed_metal_draw = Draw::new(gpu, closed_metal, noon);
        let closed_metal_bytes = closed_metal_draw.settle(SETTLE_FRAMES);
        let closed_metal_rgb = rgb(
            &closed_metal_draw.scene.view,
            &closed_metal_bytes,
            Vec3::new(0.0, 1.6, -2.0),
        );
        let closed_metal_lum = linear_lum(closed_metal_rgb);
        println!(
            "smooth metal sky reflection: open {open_metal_rgb:?} ({open_metal_lum:.4}), closed {closed_metal_rgb:?} ({closed_metal_lum:.4})"
        );
        assert!(
            closed_metal_lum < open_metal_lum / 20.0,
            "smooth metal wall in closed room ({closed_metal_lum:.4}) must be under 1/20 of open sky ({open_metal_lum:.4})"
        );
    }

    // 2. Room with one doorway under a Sun behind the room (-z), so no direct sunlight enters
    // the doorway: indirect light alone makes near_door > back_wall > closed_box, while GI Off is flat.
    let door_sun = sky_light(Vec3::new(0.15, 0.55, -0.82), 1.8);
    let mut room_draw = Draw::new(gpu, box_scene(true, true), door_sun);
    let room_bytes = room_draw.settle(SETTLE_FRAMES);
    let near_door = rgb(&room_draw.scene.view, &room_bytes, Vec3::new(0.0, 0.0, 1.2));
    let back_wall = rgb(
        &room_draw.scene.view,
        &room_bytes,
        Vec3::new(0.0, 0.0, -1.6),
    );
    let near_lum = linear_lum(near_door);
    let back_lum = linear_lum(back_wall);

    let mut room_off = Draw::new(gpu, box_scene(true, false), door_sun);
    let room_off_bytes = room_off.settle(4);
    let near_off = linear_lum(rgb(
        &room_off.scene.view,
        &room_off_bytes,
        Vec3::new(0.0, 0.0, 1.2),
    ));
    let back_off = linear_lum(rgb(
        &room_off.scene.view,
        &room_off_bytes,
        Vec3::new(0.0, 0.0, -1.6),
    ));
    println!(
        "room doorway (shaded, Sun behind room): probes near_door {near_door:?} ({near_lum:.4}) > back_wall {back_wall:?} ({back_lum:.4}) > closed ({closed_lum:.4}); GI off near {near_off:.4} vs back {back_off:.4}"
    );
    assert!(
        (near_off - back_off).abs() < 0.015,
        "doorway sample points must both be in shade (GI off near {near_off:.4}, back {back_off:.4})"
    );
    assert!(
        near_lum > back_lum,
        "near doorway ({near_lum:.4}) must be brighter than back wall ({back_lum:.4})"
    );
    assert!(
        back_lum > closed_lum,
        "room back wall ({back_lum:.4}) must be brighter than closed box ({closed_lum:.4})"
    );

    // 3. Off-screen red wall vs grey wall behind the camera.
    let wall_sun = sky_light(Vec3::new(0.0, 0.45, -0.89), 1.5);
    let mut red_draw = Draw::new(gpu, offscreen_wall_scene(RED), wall_sun);
    let red_bytes = red_draw.settle(SETTLE_FRAMES);
    let mut grey_draw = Draw::new(gpu, offscreen_wall_scene(GREY), wall_sun);
    let grey_bytes = grey_draw.settle(SETTLE_FRAMES);
    let red_floor = rgb(&red_draw.scene.view, &red_bytes, Vec3::new(0.0, 0.0, -0.8));
    let grey_floor = rgb(
        &grey_draw.scene.view,
        &grey_bytes,
        Vec3::new(0.0, 0.0, -0.8),
    );
    println!(
        "offscreen wall bounce: red_floor {red_floor:?} (r-g {}), grey_floor {grey_floor:?} (r-g {})",
        redness(red_floor),
        redness(grey_floor)
    );
    assert!(
        redness(red_floor) > redness(grey_floor),
        "floor beside off-screen red wall ({red_floor:?}) must be redder than grey ({grey_floor:?})"
    );

    // 4. Porch roof underside 3 m above white floor vs black floor.
    let roof_sun = sky_light(Vec3::new(0.3, 0.6, 0.74), 1.0);
    let mut white_roof = Draw::new(gpu, roof_underside_scene(WHITE), roof_sun);
    let white_roof_bytes = white_roof.settle(SETTLE_FRAMES);
    let mut black_roof = Draw::new(gpu, roof_underside_scene(BLACK), roof_sun);
    let black_roof_bytes = black_roof.settle(SETTLE_FRAMES);
    let over_white = rgb(
        &white_roof.scene.view,
        &white_roof_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let over_black = rgb(
        &black_roof.scene.view,
        &black_roof_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let over_white_lum = linear_lum(over_white);
    let over_black_lum = linear_lum(over_black);
    println!(
        "roof underside: over_white {over_white:?} ({over_white_lum:.4}), over_black {over_black:?} ({over_black_lum:.4})"
    );
    assert!(
        over_white_lum > over_black_lum * 1.5,
        "roof underside over white floor ({over_white_lum:.4}) must be brighter than over black ({over_black_lum:.4})"
    );

    // 4b. Probes that start inside a thin wall and move out bring no black with them: its shaded
    // face is even as soon as they are read, but for the noise of a first 64-ray sample.
    let behind = sky_light(Vec3::new(0.1, 0.6, -0.79), 1.6);
    let mut wall_draw = Draw::new(gpu, thin_wall_scene(), behind);
    let wall_bytes = wall_draw.settle(SETTLE_FRAMES);
    let evenness = thin_wall_evenness(&wall_draw.scene.view, &wall_bytes);
    println!("thin shaded wall: darkest over brightest {evenness:.3}");
    assert!(
        evenness > 0.6,
        "a thin shaded wall must be evenly lit, not blotched ({evenness:.3})"
    );

    // 5. Moving Sun from noon to horizon: roof underside far field follows within SUN_FOLLOW_FRAMES.
    white_roof.lighting = sky_light(horizon_sun(), 1.0);
    let dusk_bytes = white_roof.settle(SUN_FOLLOW_FRAMES);
    let dusk_roof = rgb(
        &white_roof.scene.view,
        &dusk_bytes,
        Vec3::new(0.0, 2.8, 0.0),
    );
    let dusk_lum = linear_lum(dusk_roof);
    println!(
        "Sun noon -> horizon ({SUN_FOLLOW_FRAMES} frames): noon {over_white:?} ({over_white_lum:.4}), horizon {dusk_roof:?} ({dusk_lum:.4})"
    );
    assert!(
        dusk_lum < over_white_lum * 0.5,
        "far field after moving Sun to horizon ({dusk_lum:.4}) must drop well below noon ({over_white_lum:.4})"
    );
}

/// A scene without probes makes nothing of theirs, and the light at a hit is the open sky's.
fn without_probes_a_hit_takes_the_open_skys_light(gpu: &crate::test_device::Opened) {
    let noon = sky_light(noon_sun(), 1.8);
    let mut ref_a = open_ground_scene(false);
    ref_a.ray_hit_radiance = true;
    ref_a.view = ref_a
        .view
        .with_display_overlay(DisplayOverlay::TracedReflection);
    let mut draw_a = Draw::new(gpu, ref_a.clone(), noon);
    let no_probe_hit_source = HitRadianceProducts::shader_source_for(1, false);
    assert!(
        no_probe_hit_source.contains("return environment_diffuse(world_normal);"),
        "without probes the indirect light at a hit is environment_diffuse"
    );
    assert!(
        !no_probe_hit_source.contains("probe_irradiance"),
        "non-probe hit_radiance must not reference probe_irradiance"
    );
    assert!(draw_a.prepared.probe_volume_stats().is_none());
    let bytes_a = draw_a.frame(true);
    assert!(
        bytes_a.iter().any(|&b| b != 0),
        "non-probe TracedReflection must draw non-zero pixels"
    );
    let mut draw_b = Draw::new(gpu, ref_a, noon);
    let bytes_b = draw_b.frame(true);
    assert_eq!(
        bytes_a, bytes_b,
        "scene without probes ray-hit bytes must match"
    );
}

/// A scene that asks for no probes makes none, every device lights those that are asked for, a cut, a
/// jump and a new device show no light from before and no black, a discarded picture commits nothing
/// and two runs give the same bytes.
pub(super) fn verify_lifecycle() {
    let Some(portable) = portable_device("the life of the probe volume") else {
        return;
    };
    let traces = ray_device(&portable.gpu, 20);
    let hardware =
        traces.capabilities.resolve_ray_structure(true) == RayStructureSelection::Enabled;
    if hardware {
        every_refusal_of_the_hardware_leaves_a_shader(&portable, &traces);
        lives_through_a_cut_a_jump_and_a_discarded_picture(&traces);
        no_picture_after_a_new_device_is_black(&ray_device(&portable.gpu, 25));
    }
    lives_through_a_cut_a_jump_and_a_discarded_picture(&portable);
    if let Some(next) = portable_device("the life of the probe volume on a new device") {
        no_picture_after_a_new_device_is_black(&next);
    }
}

/// Draw open ground and say what lights its probes.
fn lit_open_ground(
    gpu: &crate::test_device::Opened,
    caps: &DeviceCapabilities,
) -> crate::capabilities::GlobalIlluminationSelection {
    let mut draw = Draw::with_caps(
        gpu,
        caps,
        open_ground_scene(true),
        sky_light(noon_sun(), 1.8),
    );
    let bytes = draw.frame(true);
    assert!(bytes.iter().any(|&b| b != 0));
    let selection = draw.prepared.global_illumination_selection();
    assert_eq!(
        draw.prepared.probe_volume_stats().is_some(),
        selection.probes()
    );
    selection
}

fn every_refusal_of_the_hardware_leaves_a_shader(
    portable: &crate::test_device::Opened,
    traces: &crate::test_device::Opened,
) {
    let mut off = Draw::new(traces, open_ground_scene(false), sky_light(noon_sun(), 1.8));
    assert!(off.prepared.probe_volume_stats().is_none());
    assert_eq!(off.prepared.global_illumination_selection().method, None);
    drop(off.frame(true));

    let refused = |gpu: &crate::test_device::Opened, caps: &DeviceCapabilities, reason| {
        let selection = lit_open_ground(gpu, caps);
        assert_eq!(selection.ray_provider, Some(RayProvider::Compute));
        assert_eq!(
            selection.fallback,
            Some(GlobalIlluminationFallback::RayStructure(reason))
        );
    };
    let recipe = |caps: &DeviceCapabilities, name| caps.clone().with_recipe_override(name).unwrap();
    // The portable recipe, a device without ray queries, and hardware whose volume fails.
    refused(
        traces,
        &recipe(&traces.capabilities, "portable"),
        RayStructureSelection::UnsupportedRecipe,
    );
    refused(
        portable,
        &recipe(&portable.capabilities, "apple-tile"),
        RayStructureSelection::MissingRayQuery,
    );
    let failing = |providers| {
        traces
            .capabilities
            .clone()
            .with_failing_probe_volumes(providers)
    };
    refused(
        traces,
        &failing(&[RayProvider::Hardware]),
        RayStructureSelection::PreparationFailed,
    );
    // Where neither can, there is the bounce of what the camera sees.
    let neither = lit_open_ground(
        traces,
        &failing(&[RayProvider::Hardware, RayProvider::Compute]),
    );
    assert_eq!(neither.method, Some(GlobalIlluminationMethod::Screen));
    assert_eq!(neither.fallback, Some(GlobalIlluminationFallback::NotMade));

    // A contribution that refused the hardware's rays.
    let prepared = pollster::block_on(PreparedSynthetic::prepare_admitted(
        &traces.capabilities,
        &traces.queue,
        &open_ground_scene(true),
        sky_light(noon_sun(), 1.8),
        1.0,
        None,
        None,
        RayStructureSelection::UnsupportedContribution,
    ))
    .expect("prepare beside a contribution that refused rays");
    assert_eq!(
        prepared.global_illumination_selection().ray_provider,
        Some(RayProvider::Compute)
    );
}

fn no_picture_after_a_new_device_is_black(gpu: &crate::test_device::Opened) {
    let mut draw = Draw::new(gpu, open_ground_scene(true), sky_light(noon_sun(), 1.8));
    let first = draw.frame(true);
    let lit = rgb(&draw.scene.view, &first, Vec3::ZERO);
    assert!(linear_lum(lit) > 0.05, "the first picture is lit: {lit:?}");
}

fn lives_through_a_cut_a_jump_and_a_discarded_picture(gpu: &crate::test_device::Opened) {
    let noon = sky_light(noon_sun(), 1.8);
    // A camera cut, and a jump further than the innermost grid (20 m): no picture reads a probe
    // from before (it matches a freshly prepared scene) and none is black.
    {
        let horizon = sky_light(horizon_sun(), 1.0);
        let mut draw = Draw::new(gpu, open_ground_scene(true), noon);
        drop(draw.settle(12));

        // Camera cut in the same frame as a Sun change (noon -> horizon):
        // must match a freshly prepared scene under horizon Sun byte for byte.
        draw.lighting = horizon;
        draw.scene.view = draw.scene.view.with_history_reset(true);
        let after_cut = draw.frame(true);
        let mut fresh_cut = Draw::new(gpu, open_ground_scene(true), horizon);
        let fresh_cut_bytes = fresh_cut.frame(true);
        assert_eq!(
            after_cut, fresh_cut_bytes,
            "first frame after camera cut must not read stale probes from before"
        );
        let cut_rgb = rgb(&draw.scene.view, &after_cut, Vec3::new(0.0, 0.0, 0.0));
        assert!(
            linear_lum(cut_rgb) > 0.01,
            "first frame after camera cut must blend from sky and never be black: {cut_rgb:?}"
        );

        // Teleport 40 m (> 20 m innermost grid) with NO history_reset flag:
        // Put a closed dark box at x = 0 and open sunlit ground at x = 40 in the same scene
        // under the same noon Sun (so atmosphere LUTs and instance counts are identical).
        // Settle inside the dark box at x = 0, then move to open ground at x = 40; probe_volume
        // must reset via >20 m grid overflow and match a freshly prepared scene at x = 40.
        let mut tp_scene = box_scene(false, true);
        tp_scene.ambient_occlusion = AmbientOcclusionRequest::Off;
        let next_id = u32::try_from(tp_scene.instances.len()).expect("instance id fits in u32");
        tp_scene.instances.push(cube(
            next_id,
            0,
            Vec3::new(40.0, -0.2, 0.0),
            Vec3::new(12.0, 0.2, 12.0),
        ));
        tp_scene.view = tp_scene.view.with_exposure(TEST_EXPOSURE).unwrap();
        let mut tp_draw = Draw::new(gpu, tp_scene.clone(), noon);
        drop(tp_draw.settle(12));

        let far_eye = [40.0, 1.8, 1.2];
        let far_target = [40.0, 0.0, -0.3];
        let mut far_scene = tp_scene;
        far_scene.view =
            SyntheticView::perspective(far_eye, far_target, [0.0, 1.0, 0.0], 0.9, 1.0, 0.05, 80.0)
                .unwrap()
                .with_exposure(TEST_EXPOSURE)
                .unwrap();
        tp_draw.scene = far_scene.clone();
        let after_teleport = tp_draw.frame(true);
        let mut fresh_far = Draw::new(gpu, far_scene, noon);
        let fresh_far_bytes = fresh_far.frame(true);
        // Without history_reset, screen-space bounce keeps its temporal blue-noise phase
        // (+/-1-3 sRGB LSBs), whereas probe_volume resets on the >20 m grid overflow so no
        // stale dark-box probe leaks into the open-ground frame.
        let max_channel_diff = after_teleport
            .iter()
            .zip(&fresh_far_bytes)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let tp_rgb = rgb(
            &tp_draw.scene.view,
            &after_teleport,
            Vec3::new(40.0, 0.0, 0.0),
        );
        let fresh_rgb = rgb(
            &fresh_far.scene.view,
            &fresh_far_bytes,
            Vec3::new(40.0, 0.0, 0.0),
        );
        assert!(
            max_channel_diff <= 3 && (linear_lum(tp_rgb) - linear_lum(fresh_rgb)).abs() < 0.005,
            "first frame after move further than innermost grid must not read stale probes from before: tp={tp_rgb:?}, fresh={fresh_rgb:?}, max_diff={max_channel_diff}"
        );
        assert!(
            linear_lum(tp_rgb) > 0.05,
            "first frame after teleport must not be black: {tp_rgb:?}"
        );
    }

    // A discarded frame commits no probe update, and two fixed runs give identical bytes.
    {
        let mut run_a = Draw::new(gpu, box_scene(true, true), noon);
        let mut run_b = Draw::new(gpu, box_scene(true, true), noon);
        for _ in 0..8 {
            run_a.frame(false);
            run_b.frame(false);
        }
        // Discard a frame on run_b before submitting the 9th frame.
        run_b.discard_frame();
        let bytes_a = run_a.frame(true);
        let bytes_b = run_b.frame(true);
        assert_eq!(
            bytes_a, bytes_b,
            "discarded frame must commit no probe update and fixed runs must be byte-identical"
        );
    }
}
