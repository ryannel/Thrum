use super::*;
use crate::{Angle, Pose3d, Rot3, Transform3d, seconds};

fn at(position: [f32; 3], turn: f32) -> Followed {
    let [x, y, z] = position;
    let place = Transform3d::at(x, y, z).turned_y(Angle::degrees(turn));
    Followed {
        pose: Pose3d::sample(place, None, 1.0, false, false),
        reach: [0.0; 3],
        middle: None,
        snap: false,
        velocity: [0.0; 3],
        moved: Some(0.0),
    }
}

#[track_caller]
fn near(got: [f32; 3], want: [f32; 3]) {
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4),
        "{got:?} is not {want:?}"
    );
}

#[test]
fn each_rig_stands_and_looks_where_it_says() {
    let settle = |mut camera: Camera3d, turn: f32| {
        camera.settle(Some(at([2.0, 1.0, 3.0], turn)), Room::default(), false, 0.0);
        camera
    };
    let fixed = settle(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0, 1.0, 0.0]), 0.0);
    near(fixed.eye(), [0.0, 1.0, 5.0]);
    near(fixed.direction(), [0.0, 0.0, -1.0]);

    let beside = settle(
        Camera3d::following_my_character().offset(0.0, 0.0, 6.0),
        90.0,
    );
    near(beside.eye(), [2.0, 1.0, 9.0]);
    near(beside.direction(), [0.0, 0.0, -1.0]);

    // A quarter turn faces -x, so the camera stands behind on +x.
    let orbit = Camera3d::orbiting_my_character()
        .distance(5.0)
        .height(1.0)
        .pitch(0.0);
    let orbit = settle(orbit, 90.0);
    near(orbit.eye(), [7.0, 2.0, 3.0]);
    near(orbit.direction(), [-1.0, 0.0, 0.0]);

    let eyes = settle(Camera3d::eyes_of_my_character().height(1.7), 90.0);
    near(eyes.eye(), [2.0, 2.7, 3.0]);
    near(eyes.direction(), [-1.0, 0.0, 0.0]);

    let shoulder = Camera3d::orbiting_my_character()
        .offset(1.0, 0.0, 0.0)
        .pitch(0.0);
    let shoulder = settle(shoulder.distance(4.0).height(0.0), 0.0);
    near(shoulder.eye(), [3.0, 1.0, 7.0]);
}

#[test]
fn an_orbit_stays_above_level_ground() {
    let mut camera = Camera3d::orbiting_my_character().pitch(60.0).distance(10.0);
    let room = Room {
        ground: Some(0.0),
        level: None,
    };
    camera.settle(Some(at([0.0; 3], 0.0)), room, false, 0.0);
    assert!(
        (camera.eye()[1] - CLEARANCE).abs() < 1e-4,
        "{:?}",
        camera.eye()
    );
    assert!(camera.direction()[1] > 0.8);
}

#[test]
fn damping_gives_the_same_view_at_any_picture_rate() {
    let run = |rate: u32| {
        let mut camera = Camera3d::orbiting_my_character().damping(seconds(0.2));
        camera.settle(Some(at([0.0; 3], 0.0)), Room::default(), true, 0.0);
        let mut views = Vec::new();
        for picture in 1..=rate {
            let time = picture as f32 / rate as f32;
            // Run one way, then turn back: straight between tenths of a second.
            let run = if time < 0.5 { time } else { 1.0 - time } * 8.0;
            camera.settle(
                Some(at([run, 0.0, 0.0], run * 20.0)),
                Room::default(),
                false,
                1.0 / rate as f32,
            );
            if picture % (rate / 10) == 0 {
                views.push(camera.view());
            }
        }
        views
    };
    let reference = run(30);
    assert!((reference[4].eye[0] - reference[0].eye[0]).abs() > 1.0);
    for rate in [60, 120] {
        for (view, want) in run(rate).iter().zip(&reference) {
            let apart = Point::from_array(view.eye).distance(Point::from_array(want.eye));
            assert!(apart < 1e-3, "{apart} m apart at {rate} pictures a second");
        }
    }
}

#[test]
fn a_look_turns_the_view_and_holds_while_a_menu_has_the_input() {
    #[derive(crate::Actions)]
    struct Walk {
        #[bind(Mouse::look_x())]
        look: crate::Heading,
    }
    let mut camera = Camera3d::eyes_of_my_character().look(Walk::LOOK);
    assert!(camera.same_rig(&Camera3d::eyes_of_my_character().look(Walk::LOOK)));
    camera.turn_to(Some([std::f32::consts::FRAC_PI_2, 0.0]));
    camera.settle(Some(at([0.0; 3], 0.0)), Room::default(), false, 0.0);
    near(camera.direction(), [-1.0, 0.0, 0.0]);
    camera.turn_to(None);
    camera.settle(Some(at([0.0; 3], 0.0)), Room::default(), false, 0.0);
    near(camera.direction(), [-1.0, 0.0, 0.0]);
}

#[test]
fn a_cut_and_a_teleport_land_at_once_and_a_run_does_not() {
    let mut camera = Camera3d::following_my_character().damping(seconds(0.5));
    let step = |camera: &mut Camera3d, x: f32, snap: bool| {
        let followed = Followed {
            snap,
            ..at([x, 0.0, 0.0], 0.0)
        };
        camera.settle(Some(followed), Room::default(), false, 0.02)
    };
    step(&mut camera, 0.0, true);
    assert!(!step(&mut camera, 10.0, false));
    assert!(camera.eye()[0] < 2.0);
    assert!(step(&mut camera, 10.0, true), "a teleport cuts the view");
    near(camera.eye(), [10.0, 2.0, 6.0]);
    assert!(!step(&mut camera, 20.0, false));
    camera.cut();
    assert!(step(&mut camera, 20.0, false), "a cut cuts the view");
    near(camera.eye(), [20.0, 2.0, 6.0]);
}

#[test]
fn an_ease_arrives_on_the_other_camera_and_asking_again_does_not_restart_it() {
    let from = Camera3d::looking_at([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]);
    let to = Camera3d::looking_at([10.0, 0.0, 0.0], [0.0, 0.0, 0.0]).fov(30.0);
    let mut camera = from;
    camera.settle(None, Room::default(), false, 0.1);
    let mut seen = Vec::new();
    for _ in 0..5 {
        camera.ease_to(to, seconds(0.4));
        assert!(
            !camera.settle(None, Room::default(), false, 0.1),
            "an ease is no cut"
        );
        seen.push(camera.view());
        camera.advance(0.1);
    }
    near(seen[0].eye, [0.0, 0.0, 10.0]);
    near(seen[2].eye, [5.0, 0.0, 5.0]);
    assert!((seen[2].fov - 40.0).abs() < 1e-3);
    near(seen[4].eye, [10.0, 0.0, 0.0]);
    near(camera.direction(), [-1.0, 0.0, 0.0]);
}

#[test]
fn a_replaced_camera_cuts_only_when_it_jumps() {
    let mut last = Camera3d::looking_at([0.0, 1.0, 5.0], [0.0, 1.0, 0.0]);
    last.settle(None, Room::default(), true, 0.0);
    let mut replace = |eye: [f32; 3]| {
        let mut next = Camera3d::looking_at(eye, [0.0, 1.0, 0.0]);
        next.carry_view(&last);
        let cut = next.settle(None, Room::default(), false, 0.02);
        next.advance(0.02);
        last = next;
        cut
    };
    assert!(!replace([0.1, 1.0, 5.0]));
    assert!(replace([4.0, 1.0, 5.0]));
    // One that drives on at 5 m a picture, shown some places twice, cuts at the start alone.
    let mut x = 4.0;
    let mut drive = |cells: &[f32]| {
        let cuts = cells.iter().map(|way| {
            x += way;
            let mut next = Camera3d::looking_at([x, 1.0, 5.0], [x + 9.0, 1.0, 5.0]);
            next.carry_view(&last);
            let cut = next.settle(None, Room::default(), false, 0.02);
            next.advance(0.02);
            last = next;
            usize::from(cut)
        });
        cuts.sum::<usize>()
    };
    assert_eq!(drive(&[5.0; 40]), 1);
    assert_eq!(drive(&[0.0, 10.0].repeat(20)), 0);
    assert_eq!(drive(&[5.0, 5.0, 60.0, 5.0]), 1);
}

#[test]
fn a_ray_runs_through_the_point_it_was_asked_for() {
    let mut camera = Camera3d::looking_at([0.0, 4.0, 4.0], [0.0, 0.0, 0.0]).fov(90.0);
    camera.observe_viewport([800.0, 400.0]);
    camera.settle(None, Room::default(), false, 0.0);
    let middle = camera.ray([400.0, 200.0]);
    near(middle.origin.f32(), [0.0, 4.0, 4.0]);
    near(middle.at_height(0).expect("ground").f32(), [0.0, 0.0, 0.0]);
    // The top of a 90 degree view tilted down by 45 looks level, and meets no ground.
    near(camera.ray([400.0, 0.0]).direction.f32(), [0.0, 0.0, -1.0]);
    // Twice as wide as tall, its edge is twice as far to the side.
    let edge = camera.ray([800.0, 200.0]);
    let [x, y] = camera
        .view()
        .pixel(edge.at(7).f32(), [800.0, 400.0])
        .expect("in front");
    assert!((x - 800.0).abs() < 1e-2 && (y - 200.0).abs() < 1e-2);
    let edge = edge.direction.f32();
    assert!((edge[0] - 2.0 / 5.0_f32.sqrt()).abs() < 1e-4, "{edge:?}");
}

#[test]
fn a_shake_dies_away_and_leaves_the_view_where_it_was() {
    let mut camera = Camera3d::looking_at([0.0, 1.0, 5.0], [0.0, 1.0, 0.0]);
    camera.settle(None, Room::default(), false, 0.0);
    let still = camera.view();
    camera.shake(0.5);
    let mut moved = 0.0_f32;
    for picture in 0..30 {
        camera.settle(None, Room::default(), false, 1.0 / 60.0);
        camera.apply_shake(picture as f32 / 60.0, 1.0);
        let away = Point::from_array(camera.eye()).distance(Point::from_array(still.eye));
        assert!(away < 0.75);
        moved = moved.max(away);
    }
    assert!(moved > 0.05);
    assert_eq!(camera.view(), still);
}

#[test]
fn eyes_with_no_look_lean_with_the_body() {
    let mut camera = Camera3d::eyes_of_my_character().height(0.0);
    let mut followed = at([0.0; 3], 0.0);
    followed.pose.rotation = Rot3::turned([0.0, 0.0, std::f32::consts::FRAC_PI_2]);
    camera.settle(Some(followed), Room::default(), false, 0.0);
    near(camera.view().up(), [-1.0, 0.0, 0.0]);
}

#[test]
fn a_yaw_turns_the_view_on_top_of_the_character_and_the_look() {
    let settle = |mut camera: Camera3d| {
        camera.settle(Some(at([0.0; 3], 90.0)), Room::default(), false, 0.0);
        camera
    };
    // A quarter turn faces -x, and another faces +z.
    for camera in [
        Camera3d::eyes_of_my_character(),
        Camera3d::orbiting_my_character().pitch(0.0),
    ] {
        near(settle(camera.yaw(90.0)).direction(), [0.0, 0.0, 1.0]);
        assert!(!camera.same_rig(&camera.yaw(90.0)));
        near(settle(camera.yaw(f32::NAN)).direction(), [-1.0, 0.0, 0.0]);
    }
}

#[test]
fn a_camera_with_no_place_keeps_the_last_one_and_a_far_one_stays_in_reach() {
    let nowhere = f32::NAN;
    for eye in [
        [nowhere, 0.0, 0.0],
        [0.0, f32::INFINITY, 0.0],
        [0.0, 0.0, f32::NEG_INFINITY],
    ] {
        let mut camera = Camera3d::looking_at([1.0, 2.0, 3.0], [1.0, 2.0, 0.0]);
        camera.settle(None, Room::default(), false, 0.0);
        let good = camera.view();
        let mut lost = Camera3d::looking_at(eye, [0.0; 3]);
        lost.carry_view(&camera);
        lost.settle(None, Room::default(), false, 0.0);
        assert_eq!(lost.view(), good, "{eye:?}");
        // A first view with no place at all still has one.
        let first = Camera3d::looking_at(eye, [0.0; 3]).view();
        assert!(first.eye.iter().all(|axis| axis.is_finite()) && first.rotation.is_finite());
    }
    let far = Camera3d::looking_at([1e30, 2e6, 0.0], [0.0; 3]).view();
    assert_eq!(
        far.eye.map(f32::to_bits),
        [FURTHEST, FURTHEST, 0.0].map(f32::to_bits)
    );
    assert!(far.rotation.is_finite());
}

/// A car that goes a way of its own, and where a chasing camera has it after some seconds.
fn chased(
    camera: &Camera3d,
    room: Room<'_>,
    (seconds, rate): (f32, f32),
    way: impl Fn(f32) -> ([f32; 3], f32),
) -> Camera3d {
    let mut camera = *camera;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few seconds of pictures"
    )]
    let pictures = (seconds * rate) as u16;
    for picture in 0..=pictures {
        let (position, turn) = way(f32::from(picture) / rate);
        let followed = Followed {
            moved: Some(1.0 / rate),
            ..at(position, turn)
        };
        camera.settle(Some(followed), room, false, 1.0 / rate);
        camera.advance(1.0 / rate);
    }
    camera
}

#[test]
fn a_chasing_camera_keeps_its_distance_at_any_speed_and_widens() {
    let chase = Camera3d::chasing_my_character().distance(7.0).height(2.0);
    let still = chased(&chase, Room::default(), (0.5, 60.0), |_| ([0.0; 3], 90.0));
    near(still.eye(), [7.0, 2.0, 0.0]);
    let aim = still.direction();
    assert!(aim[0] < -0.99 && aim[1] < -0.1, "{aim:?}");
    assert!((still.view().fov - 50.0).abs() < 1e-4);
    for speed in [20.0, 70.0] {
        let fast = chased(&chase, Room::default(), (3.0, 90.0), |time| {
            ([0.0, 0.0, -speed * time], 0.0)
        });
        let [x, y, z] = fast.eye();
        assert!(x.abs() < 1e-3 && (y - 2.0).abs() < 1e-3);
        assert!((z + speed * 3.0 - 7.0).abs() < 0.02, "{z} at {speed}");
        assert!(fast.view().fov > 50.0 + speed / 10.0);
    }
}

#[test]
fn a_chase_shows_the_brakes_a_slide_and_a_bend() {
    let chase = Camera3d::chasing_my_character();
    // From 40 metres a second in two, and half a second into it.
    let braked = |time: f32| {
        let past = (time - 2.0).max(0.0);
        ([0.0, 0.0, -40.0 * time + 10.0 * past * past], 0.0)
    };
    let stops = chased(&chase, Room::default(), (2.5, 120.0), braked);
    let behind = stops.eye()[2] - braked(2.5).0[2];
    assert!(behind > 6.2 && behind < 6.8, "{behind} m behind");
    // Its nose is 30 degrees to the left of its way.
    let slides = chased(&chase, Room::default(), (2.0, 120.0), |time| {
        ([0.0, 0.0, -20.0 * time], 30.0)
    });
    let [x, _, z] = slides.direction();
    let looks = (-x).atan2(-z).to_degrees();
    assert!(looks > 14.0 && looks < 22.0, "{looks} degrees");
    // At 60 degrees a second, it trails by a sixth of a second.
    let turns = chased(&chase, Room::default(), (2.0, 120.0), |time| {
        ([0.0; 3], 60.0 * time)
    });
    let [x, _, z] = turns.direction();
    let trails = 120.0 - (-x).atan2(-z).to_degrees();
    assert!(trails > 8.5 && trails < 10.5, "{trails} degrees");
}

#[test]
fn a_chase_is_about_the_same_at_any_picture_rate_and_stays_above_the_ground() {
    let bend = |time: f32| {
        let turn = time * 0.6;
        let radius = 25.0 / 0.6;
        let place = [radius * (turn.cos() - 1.0), 0.5, -radius * turn.sin()];
        (place, turn.to_degrees())
    };
    let chase = Camera3d::chasing_my_character();
    let slow = chased(&chase, Room::default(), (3.0, 30.0), bend);
    let fast = chased(&chase, Room::default(), (3.0, 240.0), bend);
    let apart = Point::from_array(slow.eye()).distance(Point::from_array(fast.eye()));
    assert!(apart < 0.3, "{apart} m apart");
    // Nose down in the air, its place would be under ground.
    let mut dives = at([0.0, 0.6, 0.0], 0.0);
    dives.pose.rotation = Rot3::about(vec3(1, 0, 0), Angle::degrees(40));
    let room = Room {
        ground: Some(0.0),
        ..Room::default()
    };
    let mut camera = chase;
    camera.settle(Some(dives), room, false, 0.0);
    assert!(camera.eye()[1] > 0.19, "{:?}", camera.eye());
}
