//! What a player sees of the light that bounces and of daylight at the edges of a room, put in
//! numbers: a flat ceiling takes light without patches, a lawn darkens evenly at dusk, and no
//! daylight comes through the joints of a closed room.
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

/// Rooms of 15 cm walls that are shut, under a Sun that grazes each wall and corner in turn. Every
/// ray to it ends in the roof or a wall, some of them a few centimetres from where they start.
#[test]
fn no_daylight_comes_through_the_joints_of_a_closed_room_gpu() {
    let Some(gpu) = portable_device("the joints of a closed room") else {
        return;
    };
    for turned in [0.0_f32, 37.0] {
        let turn = Mat3::from_rotation_y(turned.to_radians());
        let mut scene = closed_white_room();
        for row in &mut scene.instances {
            for axis in 0..3 {
                let [current, normal] = [row.current[axis], row.normal[axis]]
                    .map(|[x, y, z, _]| turn * Vec3::new(x, y, z));
                row.current[axis][..3].copy_from_slice(&current.to_array());
                row.normal[axis][..3].copy_from_slice(&normal.to_array());
            }
            let [x, y, z, _] = row.current[3];
            row.current[3][..3].copy_from_slice(&(turn * Vec3::new(x, y, z)).to_array());
            row.previous = row.current;
        }
        let [eye, target] = [[2.3, 1.6, 2.2], [-1.4, 1.35, -1.6]]
            .map(|place| (turn * Vec3::from_array(place)).to_array());
        scene.view = SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 1.4, 1.0, 0.05, 80.0)
            .unwrap()
            .with_exposure(1.0 / 4_000.0)
            .unwrap();
        let mut room = Draw::new(&gpu, scene, sky_light(sun_at(35.0, 20.0), 1.6));
        for [bearing, height] in [
            [20.0, 35.0],
            [20.0, 60.0],
            [20.0, 12.0],
            [60.0, 20.0],
            [110.0, 60.0],
            [250.0, 70.0],
            [290.0, 45.0],
        ] {
            room.lighting = sky_light(sun_at(height, bearing), 1.6);
            let bytes = room.settle(2);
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
            let place = [at % EXTENT as usize, at / EXTENT as usize];
            println!("turned {turned}, Sun {bearing} {height}: brightest {light:.4} at {place:?}");
            assert!(
                light < 0.02,
                "daylight at {place:?} in a closed room turned by {turned}, the Sun at {bearing} and {height} up: {light:.3}"
            );
        }
    }
}
