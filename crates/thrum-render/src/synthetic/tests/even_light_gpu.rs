//! What a player sees of the light that bounces and of daylight at the edges of a room, put in
//! numbers: a flat ceiling takes light without patches, also while a door opens, a fast car leaves no
//! trail of its colour, a lawn darkens evenly at dusk, no daylight comes through the joints of a
//! closed room, and the ground is dark where a round foot meets it.
use super::probe_volume_gpu::{
    Draw, EXTENT, base_scene, both_ways, closed_white_room, cube, linear_lum, portable_device, rgb,
    sky_light,
};
use super::*;
use glam::{Mat3, Vec3};

/// The way to a Sun so many degrees up and round.
fn sun_at(height: f32, bearing: f32) -> Vec3 {
    let (up, level) = height.to_radians().sin_cos();
    let (x, z) = bearing.to_radians().sin_cos();
    Vec3::new(x * level, up, z * level)
}

/// Seven metres by six and 2.7 m high, with an open door in the wall that the Sun shines on. Its
/// patch on the floor is the only light, a few metres from most of the ceiling.
fn room_with_a_door() -> SyntheticScene {
    let mut scene = base_scene([0.0, 0.3, 2.5], [0.0, 2.7, -0.6], true);
    scene.view = SyntheticView::perspective(
        [0.0, 0.3, 2.5],
        [0.0, 2.7, -0.6],
        [0.0, 1.0, 0.0],
        1.7,
        1.0,
        0.05,
        80.0,
    )
    .unwrap()
    .with_exposure(1.0 / 4_000.0)
    .unwrap();
    scene.materials = vec![MaterialRecord {
        base_rgba: [0.72, 0.68, 0.6, 1.0],
        ..Default::default()
    }];
    scene.instances = [
        ([0.0, -0.5, 0.0], [40.0, 0.5, 40.0]),
        ([0.0, 2.775, 0.0], [3.5, 0.075, 3.0]),
        ([-1.925, 1.35, -2.925], [1.575, 1.35, 0.075]),
        ([2.125, 1.35, -2.925], [1.375, 1.35, 0.075]),
        ([0.2, 2.4, -2.925], [0.55, 0.3, 0.075]),
        ([0.0, 1.35, 2.925], [3.5, 1.35, 0.075]),
        ([-3.425, 1.35, 0.0], [0.075, 1.35, 3.0]),
        ([3.425, 1.35, 0.0], [0.075, 1.35, 3.0]),
    ]
    .into_iter()
    .zip(0..)
    .map(|((middle, half), slot)| cube(slot, 0, middle.into(), half.into()))
    .collect();
    scene
}

/// How uneven the light along the ceiling is: at each place, how much more or less it has than the
/// two half a metre to either side make one expect, as a share of its own light, and the root of
/// the mean square of that. A fall of light however steep has little of it, and patches have much.
fn patches(draw: &Draw<'_>, bytes: &[u8]) -> f32 {
    let light = |x: i32, z: i32| {
        let place = Vec3::new(x as f32 * 0.25, 2.7, z as f32 * 0.25);
        linear_lum(rgb(&draw.scene.view, bytes, place))
            .max(1e-3)
            .ln()
    };
    let mut sum = 0.0;
    let mut count = 0.0;
    for x in -8..=8 {
        for z in -7..=3 {
            let here = light(x, z);
            for [across, along] in [[2, 0], [0, 2]] {
                let beside = light(x - across, z - along) + light(x + across, z + along);
                sum += (0.5 * beside - here).powi(2);
                count += 1.0;
            }
        }
    }
    (sum / count).sqrt()
}

#[test]
fn light_from_a_door_falls_across_a_ceiling_without_patches_gpu() {
    for (provider, gpu) in both_ways("a ceiling lit from a door") {
        let sun = sky_light(sun_at(35.0, 170.0), 1.8);
        let mut room = Draw::new(&gpu, room_with_a_door(), sun).lit_by(provider);
        let first = room.frame(true);
        let first = patches(&room, &first);
        let settled = room.settle(60);
        let light = linear_lum(rgb(&room.scene.view, &settled, Vec3::new(0.0, 2.7, -1.5)));
        let settled = patches(&room, &settled);
        println!("{provider:?}: unevenness first {first:.3}, settled {settled:.3}, at {light:.3}");
        assert!((0.05..0.9).contains(&light), "the ceiling is lit: {light}");
        assert!(first < 0.08, "patches after a cut: {first:.3}");
        assert!(settled < 0.045, "patches on the ceiling: {settled:.3}");
    }
}

/// The door of that room slides open in half a second, on a lawn in the Sun. Its light grows through
/// the room as one soft fall: the ceiling has no patches of its own while the light comes, and never
/// loses what it had.
#[test]
fn light_grows_without_patches_as_a_door_opens_gpu() {
    for (provider, gpu) in both_ways("a door that opens") {
        let mut scene = room_with_a_door();
        scene.materials.push(MaterialRecord {
            base_rgba: [0.25, 0.4, 0.08, 1.0],
            ..Default::default()
        });
        scene.instances[0] = cube(0, 0, Vec3::new(0.0, -0.5, 0.0), Vec3::new(3.5, 0.5, 3.0));
        let lawn = [Vec3::new(0.0, -0.51, 0.0), Vec3::new(40.0, 0.5, 40.0)];
        let door = [Vec3::new(0.2, 1.05, -3.085), Vec3::new(0.55, 1.05, 0.075)];
        scene.instances.push(cube(8, 1, lawn[0], lawn[1]));
        scene.instances.push(cube(9, 0, door[0], door[1]));
        let mut room = Draw::new(&gpu, scene, sky_light(sun_at(35.0, 170.0), 1.8)).lit_by(provider);
        room.settle(60);
        let (mut uneven, mut lights) = (Vec::new(), Vec::new());
        for step in 1..=60_u16 {
            let open = f32::from(step.min(30)) / 30.0;
            room.go(9, door[0] + Vec3::X * 1.155 * open);
            let bytes = room.frame(step % 3 == 0);
            if step % 3 == 0 {
                uneven.push(patches(&room, &bytes));
                let ceiling = Vec3::new(0.0, 2.7, -1.5);
                lights.push(linear_lum(rgb(&room.scene.view, &bytes, ceiling)));
            }
        }
        println!("{provider:?}: unevenness every 3 pictures {uneven:.2?}, light {lights:.2?}");
        assert!(lights[0] < 0.01, "the shut room is dark: {lights:.3?}");
        assert!(lights[14] > 0.1, "the open door lights it: {lights:.3?}");
        let mut most = 0.0_f32;
        for light in &lights {
            assert!(
                *light > 0.9 * most - 0.002,
                "the light goes back: {lights:.3?}"
            );
            most = most.max(*light);
        }
        let worst = uneven.iter().copied().fold(0.0, f32::max);
        assert!(worst < 0.27, "patches as the door opens: {uneven:.2?}");
        let shown = lights
            .iter()
            .zip(&uneven)
            .filter(|(light, _)| **light > 0.02);
        let shown = shown.map(|(_, uneven)| *uneven).fold(0.0, f32::max);
        assert!(shown < 0.12, "patches that one can see: {uneven:.2?}");
        let open = uneven[12..].iter().copied().fold(0.0, f32::max);
        assert!(open < 0.1, "patches once it is open: {uneven:.2?}");
    }
}

/// A red car goes by at 28 metres a second, 100 km/h, with the camera beside it. The road behind it
/// has the colour of a clean road, and close to it no more red than one that stands still gives.
#[test]
fn a_fast_car_leaves_no_trail_of_its_colour_gpu() {
    const STEP: f32 = 28.0 / 60.0;
    const BEHIND: [f32; 5] = [3.0, 5.0, 7.0, 9.0, 11.0];
    const READINGS: u16 = 16;
    let coloured = |[r, g, b]: [f32; 3]| MaterialRecord {
        base_rgba: [r, g, b, 1.0],
        ..Default::default()
    };
    for (provider, gpu) in both_ways("a road behind a car") {
        let mut scene = base_scene([0.0, 4.0, 11.0], [0.0; 3], true);
        scene.materials = vec![
            coloured([0.18, 0.18, 0.18]),
            coloured([0.8, 0.03, 0.02]),
            coloured([0.3, 0.35, 0.1]),
        ];
        scene.instances = vec![
            cube(0, 0, Vec3::new(0.0, -0.5, 0.0), Vec3::new(400.0, 0.5, 4.0)),
            cube(1, 1, Vec3::new(-60.0, 0.8, 0.0), Vec3::new(2.1, 0.6, 0.9)),
            cube(
                2,
                2,
                Vec3::new(0.0, -0.52, 0.0),
                Vec3::new(400.0, 0.5, 400.0),
            ),
        ];
        let mut road = Draw::new(&gpu, scene, sky_light(sun_at(40.0, 30.0), 3.0)).lit_by(provider);
        let mut at = -60.0;
        let mut drive = |road: &mut Draw<'_>, by: f32, capture: bool| {
            at += by;
            road.go(1, Vec3::new(at, 0.8, 0.0));
            let eye = [at - 6.0, 4.0, 11.0];
            let target = [at - 6.0, 0.0, 0.0];
            road.scene.view =
                SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 1.4, 1.0, 0.05, 300.0)
                    .unwrap()
                    .with_exposure(1.0 / 40_000.0)
                    .unwrap();
            let bytes = road.frame(capture);
            if !capture {
                return [0.0; 5];
            }
            // How much more red to blue there is than at the edge of the road.
            let warmth = |behind: f32, z: f32| {
                let place = Vec3::new(at - behind, 0.0, z);
                let [r, _, b] = rgb(&road.scene.view, &bytes, place).map(f32::from);
                (r / b).powf(2.2)
            };
            let clean = warmth(9.0, 3.7);
            BEHIND.map(|behind| {
                let across = [-1.0, 0.0, 1.0].map(|z| warmth(behind, z));
                across.into_iter().fold(0.0, f32::max) / clean - 1.0
            })
        };
        let mut trail = [0.0_f32; 5];
        for picture in 0..60 + 7 * READINGS {
            let read = picture >= 60 && picture % 7 == 0;
            let warmth = drive(&mut road, STEP, read);
            for (sum, warmth) in trail.iter_mut().zip(warmth) {
                *sum += warmth / f32::from(READINGS);
            }
        }
        for _ in 0..60 {
            drive(&mut road, 0.0, false);
        }
        let stands = drive(&mut road, 0.0, true);
        println!(
            "{provider:?}: warmth {BEHIND:?} m behind a fast car {trail:.3?}, and one that stands {stands:.3?}"
        );
        assert!(
            trail[0] < stands[0] + 0.01,
            "red behind the car, {trail:.3?}, and {stands:.3?} once it stands"
        );
        assert!(
            trail[1..].iter().all(|warmth| warmth.abs() < 0.015),
            "a trail behind the car: {trail:.3?}"
        );
    }
}

/// A lawn round a box while the Sun goes from 1 degree below the horizon to 5 in six seconds, in
/// which most of the light goes. Halfway and at the end the evening stops, and the lawn is already
/// as it then stays: no part of it glows for a while, or is dark before the rest.
#[test]
fn a_lawn_darkens_evenly_as_the_sun_sets_gpu() {
    const PLACES: [[f32; 2]; 8] = [
        [0.5, -4.0],
        [0.0, -6.0],
        [-0.6, -7.0],
        [1.0, -9.0],
        [3.0, -12.0],
        [5.0, -14.0],
        [0.0, -18.0],
        [-8.0, -14.0],
    ];
    for (provider, gpu) in both_ways("a lawn at dusk") {
        let mut scene = base_scene([0.0, 2.0, 0.0], [0.0, 0.2, -6.0], true);
        scene.materials = vec![MaterialRecord {
            base_rgba: [0.35, 0.4, 0.25, 1.0],
            ..Default::default()
        }];
        scene.instances = vec![
            cube(
                0,
                0,
                Vec3::new(0.0, -0.5, 0.0),
                Vec3::new(300.0, 0.5, 300.0),
            ),
            cube(1, 0, Vec3::new(-2.0, 1.0, -8.0), Vec3::ONE),
        ];
        let at = |step: u32| sky_light(sun_at(-1.0 - step as f32 / 90.0, 200.0), 2.0);
        let mut lawn = Draw::new(&gpu, scene, at(0)).lit_by(provider);
        lawn.settle(60);
        for (from, to, exposure) in [(0, 180, 0.03), (180, 360, 0.3)] {
            lawn.scene.view = lawn.scene.view.with_exposure(exposure).unwrap();
            let read = |lawn: &Draw<'_>, bytes: &[u8]| {
                PLACES.map(|[x, z]| linear_lum(rgb(&lawn.scene.view, bytes, Vec3::new(x, 0.0, z))))
            };
            for step in from + 1..to {
                lawn.lighting = at(step);
                lawn.frame(false);
            }
            lawn.lighting = at(to);
            let bytes = lawn.frame(true);
            let evening = read(&lawn, &bytes);
            let bytes = lawn.settle(240);
            let stays = read(&lawn, &bytes);
            let shares: Vec<_> = (evening.iter().zip(stays))
                .map(|(then, now)| then / now)
                .collect();
            let least = shares.iter().copied().fold(f32::MAX, f32::min);
            let most = shares.iter().copied().fold(0.0, f32::max);
            println!("{provider:?}: after {to} pictures {evening:.3?}, of what stays {shares:.2?}");
            assert!((0.05..0.9).contains(&stays[4]), "exposed: {stays:.3?}");
            assert!(
                least > 0.93 && most < 1.07,
                "parts of the lawn lag at {to}: {shares:.2?}"
            );
        }
    }
}

/// The brightest pixel of a picture, and its light.
fn brightest(bytes: &[u8]) -> ([usize; 2], f32) {
    let (at, light) = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| linear_lum([r, g, b]))
        .enumerate()
        .fold(
            (0, 0.0),
            |best, now| if now.1 > best.1 { now } else { best },
        );
    ([at % EXTENT as usize, at / EXTENT as usize], light)
}

/// A shut room with 15 cm walls on the ground, turned by so many degrees and moved along X, with half
/// its size outside and a camera in one corner that looks at the other.
fn shut_room([a, h, c]: [f32; 3], turned: f32, moved: f32) -> SyntheticScene {
    const HALF_WALL: f32 = 0.075;
    let turn = Mat3::from_rotation_y(turned.to_radians());
    let place = |[x, y, z]: [f32; 3]| turn * Vec3::new(x, y, z) + Vec3::X * moved;
    let mut scene = closed_white_room();
    scene.instances = [
        ([0.0, -0.5, 0.0], [60.0, 0.5, 60.0]),
        ([0.0, 2.0 * h + HALF_WALL, 0.0], [a, HALF_WALL, c]),
        ([0.0, h, -c + HALF_WALL], [a, h, HALF_WALL]),
        ([0.0, h, c - HALF_WALL], [a, h, HALF_WALL]),
        ([-a + HALF_WALL, h, 0.0], [HALF_WALL, h, c]),
        ([a - HALF_WALL, h, 0.0], [HALF_WALL, h, c]),
    ]
    .into_iter()
    .zip(0..)
    .map(|((middle, half), slot)| {
        let mut row = cube(slot, 0, place(middle), Vec3::from(half));
        for axis in 0..3 {
            for along in [&mut row.current[axis][..3], &mut row.normal[axis][..3]] {
                along.copy_from_slice(&(turn * Vec3::from_slice(along)).to_array());
            }
        }
        row.previous = row.current;
        row
    })
    .collect();
    let eye = place([0.75 * a, 1.2 * h, 0.75 * c]).to_array();
    let target = place([-0.5 * a, h, -0.5 * c]).to_array();
    scene.view = SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 1.4, 1.0, 0.05, 80.0)
        .unwrap()
        .with_exposure(1.0 / 4_000.0)
        .unwrap();
    scene
}

/// Rooms that are shut, under a Sun that grazes each wall and corner in turn or shines nearly straight
/// at one. Every ray to it ends in the roof or a wall, some of them a few centimetres from where they
/// start, and the steps of a shadow map run along each joint at another angle. All the probes round
/// the corner of the third room stand outside, and the walls of the largest are met by probes four
/// metres apart. The first picture of a room is as dark as the rest.
#[test]
fn no_daylight_comes_through_the_joints_of_a_closed_room_gpu() {
    const ROOM: [f32; 3] = [3.0, 1.35, 3.0];
    let Some(gpu) = portable_device("the joints of a closed room") else {
        return;
    };
    for (half, turned, moved) in [
        (ROOM, 0.0, 0.0),
        (ROOM, 22.0, 0.0),
        (ROOM, 45.0, -0.8),
        ([5.0, 1.35, 4.0], 22.0, 0.0),
        ([5.0, 1.35, 4.0], 45.0, 0.0),
        ([10.0, 2.5, 8.0], 22.0, 0.0),
    ] {
        let scene = shut_room(half, turned, moved);
        let size = 2.0 * half[0];
        let mut room = Draw::new(&gpu, scene, sky_light(sun_at(35.0, 20.0), 1.6));
        let (at, first) = brightest(&room.frame(true));
        println!("{size} m turned {turned}, first picture: brightest {first:.4} at {at:?}");
        assert!(
            first < 0.02,
            "daylight at {at:?} in the first picture of a shut room of {size} m turned by {turned}: {first:.3}"
        );
        for [bearing, height] in [
            [20.0, 35.0],
            [20.0, 60.0],
            [20.0, 12.0],
            [60.0, 20.0],
            [100.0, 65.0],
            [110.0, 60.0],
            [200.0, 50.0],
            [250.0, 70.0],
            [290.0, 45.0],
        ] {
            room.lighting = sky_light(sun_at(height, bearing), 1.6);
            let (place, light) = brightest(&room.settle(2));
            println!(
                "{size} m turned {turned}, Sun {bearing} {height}: brightest {light:.4} at {place:?}"
            );
            assert!(
                light < 0.02,
                "daylight at {place:?} in a shut room of {size} m turned by {turned}, the Sun at {bearing} and {height} up: {light:.3}"
            );
        }
    }
}

/// A ball of 35 cm that stands on open ground under an even sky, as the foot of a capsule does. A
/// place `d` from where it touches loses `r³ / (d² + r²)^1.5` of the sky to it. The ball is made of
/// slabs, because the scene of these tests draws nothing but boxes.
#[test]
fn the_ground_darkens_towards_a_round_foot_gpu() {
    const BALL: f32 = 0.35;
    let Some(gpu) = portable_device("the ground at a foot") else {
        return;
    };
    let mut scene = base_scene([0.0, 1.35, 2.6], [0.0, 0.08, 0.22], false);
    scene.view = SyntheticView::perspective(
        [0.0, 1.35, 2.6],
        [0.0, 0.08, 0.22],
        [0.0, 1.0, 0.0],
        0.34,
        1.0,
        0.05,
        80.0,
    )
    .unwrap();
    scene.sun_shadows = false;
    scene.materials = vec![MaterialRecord {
        base_rgba: [0.5, 0.5, 0.5, 1.0],
        ..Default::default()
    }];
    scene.instances = vec![cube(
        0,
        0,
        Vec3::new(0.0, -0.5, 0.0),
        Vec3::new(20.0, 0.5, 20.0),
    )];
    for slab in 0..18_u16 {
        let [low, middle, high] =
            [0.0, 0.5, 1.0].map(|part| ((f32::from(slab) + part) * 10.0).to_radians());
        let [low, high] = [low, high].map(|angle| BALL * (1.0 - angle.cos()));
        // Five squares, each turned a fifth of a quarter from the last, are round to within 7%.
        let half = BALL * middle.sin() * 0.757;
        for turned in 0..5_u16 {
            let turn = Mat3::from_rotation_y((f32::from(turned) * 18.0).to_radians());
            let slot = u32::try_from(scene.instances.len()).unwrap();
            let mut row = InstanceRecord::identity(slot, 0);
            let halves = [half, 0.5 * (high - low), half];
            for (axis, half) in halves.into_iter().enumerate() {
                let along = turn.col(axis);
                row.current[axis][..3].copy_from_slice(&(along * half).to_array());
                row.normal[axis][..3].copy_from_slice(&(along / half).to_array());
            }
            row.current[3][1] = f32::midpoint(low, high);
            row.previous = row.current;
            scene.instances.push(row);
        }
    }
    let light = FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [0.0, 1.0, 0.0],
        sun_lux: 0.0,
        sun_colour: [1.0; 3],
        ambient_lux: [40_000.0; 3],
        background_radiance: [0.0; 3],
    });
    let mut open = scene.clone();
    open.ambient_occlusion = crate::capabilities::AmbientOcclusionRequest::Off;
    let [shaded, open] = [scene, open].map(|scene| {
        let mut draw = Draw::new(&gpu, scene, light);
        let bytes = draw.settle(48);
        [0.14, 0.2, 0.3].map(|d| linear_lum(rgb(&draw.scene.view, &bytes, Vec3::new(0.0, 0.0, d))))
    });
    println!("under an open sky {open:.3?}, beside the ball {shaded:.3?}");
    for ((d, shaded), open) in [0.14_f32, 0.2, 0.3].into_iter().zip(shaded).zip(open) {
        let seen = 1.0 - (BALL / d.hypot(BALL)).powi(3);
        let found = shaded / open;
        println!("{d} m from the foot: {found:.2} of the sky, and {seen:.2} is right");
        assert!((0.1..0.9).contains(&open), "exposed: {open:.3}");
        assert!(
            (found - seen).abs() < 0.12,
            "{d} m from a round foot the ground has {found:.2} of the sky, not {seen:.2}"
        );
    }
}
/// What two cubes, a light one and a dark one, show `lit` pictures after a lamp came on over them, when `dark`
/// pictures had passed before that.
fn after_a_lamp_came_on(
    gpu: &crate::test_device::Opened,
    [eye, target]: [[f32; 3]; 2],
    [light, dark_one]: [(Vec3, Vec3); 2],
    [dark, lit]: [usize; 2],
) -> Vec<f32> {
    let mut scene = base_scene(eye, target, false);
    // Turned a little, so that every edge crosses pixels.
    scene.view = SyntheticView::perspective(eye, target, [0.13, 1.0, 0.0], 0.5, 1.0, 0.05, 80.0)
        .unwrap()
        .with_exposure(1.0)
        .unwrap()
        .with_jitter_sequence(0, [EXTENT; 2])
        .with_reconstruction(true);
    scene.materials = [[0.8, 0.8, 0.8, 1.0], [0.02, 0.02, 0.02, 1.0]]
        .map(|base_rgba| MaterialRecord {
            base_rgba,
            ..Default::default()
        })
        .to_vec();
    scene.instances = vec![
        cube(0, 0, light.0, light.1),
        cube(1, 1, dark_one.0, dark_one.1),
    ];
    let lamp = |candela| SyntheticPointLight {
        position: [0.5, 0.4, 0.0],
        radius: 20.0,
        candela: [candela; 3],
        cone: None,
        body: [[0.0; 3]; 3],
        carried: None,
    };
    scene.local_lights = vec![lamp(0.3)];
    let mut room = Draw::new(gpu, scene, sky_light(sun_at(-40.0, 20.0), 0.0));
    for _ in 0..dark {
        room.frame(false);
    }
    room.scene.local_lights = vec![lamp(12.0)];
    let shown = (0..lit).map(|_| room.frame(true)).last().unwrap();
    let pixels = shown.as_chunks::<4>().0;
    pixels
        .iter()
        .map(|&[r, g, b, _]| linear_lum([r, g, b]))
        .collect()
}

/// A lamp comes on beside a dark pane that hangs in front of a wall. At the pane's edge each pixel holds some
/// of both, and what it held in the dark is no less than the pane shows and no more than the wall does. It
/// has to go all the same, or a dark line stands round the pane for half a second.
#[test]
fn a_lamp_that_comes_on_leaves_no_dark_line_round_a_pane_gpu() {
    let Some(gpu) = portable_device("a lamp comes on behind an edge") else {
        return;
    };
    let edges = |pictures| {
        after_a_lamp_came_on(
            &gpu,
            [[0.0, 0.0, 2.0], [0.0, 0.0, -3.0]],
            [
                (Vec3::new(0.0, 0.0, -3.1), Vec3::new(4.0, 4.0, 0.1)),
                (Vec3::new(0.0, 0.0, -2.9), Vec3::new(0.6, 0.6, 0.05)),
            ],
            pictures,
        )
    };
    let settled = edges([0, 48]);
    let switched = edges([24, 3]);
    // The pixels that hold some of the wall and some of the pane.
    let side = EXTENT as usize;
    let mut shares = Vec::new();
    for at in (side..side * (side - 1)).filter(|at| (1..side - 1).contains(&(at % side))) {
        let around = [at - side, at - 1, at + 1, at + side].map(|at| settled[at]);
        let wall = around.into_iter().fold(settled[at], f32::max);
        let pane = around.into_iter().fold(settled[at], f32::min);
        if pane < 0.1 * wall && (0.3..0.8).contains(&(settled[at] / wall)) {
            shares.push(switched[at] / settled[at]);
        }
    }
    let held = shares.len();
    let share = shares.iter().sum::<f32>() / held as f32;
    println!(
        "{held} pixels at the pane's edge, with {share:.2} of their light three pictures after the lamp"
    );
    assert!(held > 60, "the pane has an edge: {held} pixels");
    assert!(
        (0.85..1.15).contains(&share),
        "a dark line stays round the pane: {share:.2}"
    );
}

/// Where a wall stands on a dark floor its depth bends only a little. A pixel of the wall right above the
/// floor has some of it among the taps, so the wall's light from before the lamp came on is in reach of them.
/// In the lamp's first picture such pixels stood as dark dots along the foot of the wall.
#[test]
fn a_lamp_that_comes_on_leaves_no_dots_along_the_foot_of_a_wall_gpu() {
    let Some(gpu) = portable_device("a lamp comes on over a crease") else {
        return;
    };
    let shown = after_a_lamp_came_on(
        &gpu,
        [[0.0, 0.0, 2.0], [0.0, -0.8, -3.0]],
        [
            (Vec3::new(0.0, 1.0, -3.1), Vec3::new(4.0, 2.0, 0.1)),
            (Vec3::new(0.0, -1.1, -1.0), Vec3::new(4.0, 0.1, 4.0)),
        ],
        [24, 1],
    );
    let side = EXTENT as usize;
    let inside = (side..side * (side - 1)).filter(|at| (1..side - 1).contains(&(at % side)));
    let wall = shown.iter().copied().fold(0.0, f32::max);
    let (mut foot, mut dots) = (0, 0);
    for at in inside {
        foot += usize::from(shown[at] > 0.3 * wall && shown[at + side] < 0.15 * wall);
        let brighter = [at - side, at - 1, at + 1, at + side]
            .iter()
            .filter(|&&beside| shown[beside] > 1.6 * shown[at] && shown[beside] > 0.3 * wall)
            .count();
        dots += usize::from(brighter >= 3);
    }
    println!("{dots} dots along {foot} pixels of the wall's foot");
    assert!(foot > 60, "the wall stands on the floor: {foot} pixels");
    assert_eq!(dots, 0, "dark dots along the foot of the wall");
}
