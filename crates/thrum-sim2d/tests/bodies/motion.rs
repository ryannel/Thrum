//! WP11.1 (1) to (7) and (9): what single bodies and small groups do.
use super::{Scene, circle, entry, floor, n, square, turn, v};
use thrum_core::{StableId, profile::Number as N};
use thrum_sim2d::bodies::{Body, BodyEntry, ContactEventKind};

fn dropped(bounce: f32) -> Scene {
    // The ball's lowest point starts 10 units above the floor.
    Scene::new(vec![
        floor(),
        entry(
            2,
            Body::dynamic(circle(0.5), N::ONE)
                .at(v(0.0, 10.5))
                .bounce(n(bounce)),
        ),
    ])
}

fn gap(scene: &Scene) -> N {
    scene.body(2).position.y - n(0.5)
}

/// Heights of the lowest point at each top of flight after the first landing.
fn rebounds(scene: &mut Scene, ticks: u32) -> Vec<N> {
    let mut peaks = Vec::new();
    let mut landed = false;
    let mut previous = scene.body(2).linear.y;
    for _ in 0..ticks {
        scene.tick();
        let rising = scene.body(2).linear.y;
        landed |= !scene.contacts.is_empty() && scene.contacts.touching() > 0;
        if landed && previous > N::ZERO && rising <= N::ZERO {
            peaks.push(gap(scene));
        }
        previous = rising;
    }
    peaks
}

#[test]
fn a_ball_with_no_bounce_rests_on_the_floor_and_does_not_rise() {
    let mut scene = dropped(0.0);
    let mut landed = false;
    let mut highest_after_landing = N::ZERO;
    for _ in 0..300 {
        scene.tick();
        if landed {
            highest_after_landing = highest_after_landing.max(gap(&scene));
        }
        landed |= scene.contacts.touching() > 0;
    }
    assert!(landed);
    assert!(gap(&scene).abs() <= n(0.01), "rest gap {:?}", gap(&scene));
    assert!(
        highest_after_landing <= n(0.01),
        "rose to {highest_after_landing:?}"
    );
    assert!(scene.body(2).linear.y.abs() < n(0.01));
}

#[test]
fn a_ball_with_half_bounce_rebounds_between_two_and_three_units() {
    let mut scene = dropped(0.5);
    let peaks = rebounds(&mut scene, 240);
    let first = peaks[0];
    assert!(first > n(2.0) && first < n(3.0), "first rebound {first:?}");
}

#[test]
fn a_ball_with_full_bounce_keeps_its_rebound_for_ten_bounces() {
    let mut scene = dropped(1.0);
    let peaks = rebounds(&mut scene, 2100);
    assert!(peaks.len() >= 10, "only {} rebounds", peaks.len());
    let (first, tenth) = (peaks[0], peaks[9]);
    assert!(first > n(9.5), "first {first:?}, all {peaks:?}");
    assert!(
        (tenth - first).abs() <= first * n(0.05),
        "first {first:?}, tenth {tenth:?}, all {peaks:?}"
    );
}

fn on_slope(friction: f32) -> (Scene, thrum_core::profile::Vector) {
    // A slope of 20 degrees: cos 20° and sin 20°, as authored literals.
    let slope = turn(0.939_692_6, 0.342_020_14);
    let up = slope.rotate(v(0.0, 1.0));
    // The box's centre sits one unit above the slope's centre line: half the slope's
    // thickness and half the box's.
    let place = up;
    let scene = Scene::new(vec![
        entry(
            1,
            Body::fixed(square(10.0, 0.5))
                .turned(slope)
                .with_friction(n(friction)),
        ),
        entry(
            2,
            Body::dynamic(square(0.5, 0.5), N::ONE)
                .at(place)
                .turned(slope)
                .with_friction(n(friction)),
        ),
    ]);
    (scene, place)
}

#[test]
fn a_box_holds_on_a_twenty_degree_slope_with_friction_half() {
    let (mut scene, start) = on_slope(0.5);
    let mut furthest = N::ZERO;
    for _ in 0..300 {
        scene.tick();
        let p = scene.body(2).position;
        let dx = p.x - start.x;
        let dy = p.y - start.y;
        furthest = furthest.max((dx * dx + dy * dy).sqrt());
    }
    assert!(furthest <= n(0.01), "moved {furthest:?}");
}

#[test]
fn a_box_slides_down_a_twenty_degree_slope_with_friction_one_fifth() {
    let (mut scene, _) = on_slope(0.2);
    let down = turn(0.939_692_6, 0.342_020_14).rotate(v(-1.0, 0.0));
    let mut reached = false;
    for _ in 0..600 {
        scene.tick();
        let p = scene.body(2).position;
        // Distance travelled down the slope from its middle; the slope ends at 10.
        reached |= p.x * down.x + p.y * down.y >= n(9.5);
    }
    assert!(reached, "the box never reached the bottom of the slope");
}

#[test]
fn a_sliding_ball_comes_to_roll() {
    let mut scene = Scene::new(vec![
        floor(),
        entry(
            2,
            Body::dynamic(circle(0.5), N::ONE)
                .at(v(0.0, 0.5))
                .moving(v(5.0, 0.0)),
        ),
    ]);
    for _ in 0..120 {
        scene.tick();
    }
    let ball = scene.body(2);
    let forward = ball.linear.x;
    let rim = -(ball.angular * n(0.5));
    assert!(forward > N::ONE, "stopped at {forward:?}");
    assert!(
        (rim - forward).abs() <= forward * n(0.02),
        "rim {rim:?} forward {forward:?}"
    );
}

#[test]
fn equal_balls_meeting_head_on_with_full_bounce_exchange_velocities() {
    let ball = |x: f32, speed: f32| {
        Body::dynamic(circle(0.5), N::ONE)
            .at(v(x, 0.0))
            .moving(v(speed, 0.0))
            .bounce(N::ONE)
            .with_friction(N::ZERO)
    };
    let mut scene = Scene::new(vec![entry(1, ball(-2.0, 3.0)), entry(2, ball(2.0, -1.0))]);
    scene.settings.gravity = v(0.0, 0.0);
    for _ in 0..120 {
        scene.tick();
    }
    let (left, right) = (scene.body(1).linear.x, scene.body(2).linear.x);
    assert!((left - n(-1.0)).abs() <= n(0.01), "left {left:?}");
    assert!((right - n(3.0)).abs() <= n(0.03), "right {right:?}");
}

#[test]
fn a_kinematic_box_pushes_a_ball_and_is_not_slowed() {
    let pusher = Body::kinematic(square(0.5, 1.0))
        .at(v(-3.0, 1.0))
        .moving(v(2.0, 0.0));
    let mut scene = Scene::new(vec![
        floor(),
        entry(2, pusher),
        entry(3, Body::dynamic(circle(0.5), N::ONE).at(v(0.0, 0.5))),
    ]);
    for _ in 0..180 {
        scene.tick();
        assert_eq!(scene.body(2).linear, v(2.0, 0.0), "the pusher was slowed");
    }
    let pusher = scene.body(2).position.x;
    let ball = scene.body(3).position.x;
    assert!(pusher > n(2.9), "pusher at {pusher:?}");
    assert!(
        ball >= pusher + n(0.99),
        "ball {ball:?} behind pusher {pusher:?}"
    );
}

#[test]
fn an_impulse_at_a_corner_turns_a_box_the_way_the_lever_turns() {
    let resting = || Body::dynamic(square(1.0, 0.5), N::ONE);
    let mut corner = resting();
    corner.apply_impulse_at(v(0.0, 1.0), v(1.0, 0.5));
    assert!(
        corner.angular > N::ZERO,
        "an upward push at the right end turns anticlockwise"
    );
    let mut other = resting();
    other.apply_impulse_at(v(0.0, 1.0), v(-1.0, 0.5));
    assert!(other.angular < N::ZERO);
    let mut centre = resting();
    centre.apply_impulse_at(v(0.0, 1.0), v(0.0, 0.0));
    assert_eq!(centre.angular, N::ZERO);
    let mut scene = Scene::new(vec![entry(1, corner), entry(2, centre.at(v(5.0, 0.0)))]);
    scene.settings.gravity = v(0.0, 0.0);
    for _ in 0..10 {
        scene.tick();
    }
    assert!(scene.body(1).rotation.sin > N::ZERO);
    assert_eq!(scene.body(2).rotation.sin, N::ZERO);
}

#[test]
fn each_pair_reports_begin_presses_and_end_in_pair_order() {
    // Three balls dropped onto the floor from different heights: each lands, bounces
    // off, lands again and settles, so each pair begins, ends and begins again.
    let ball = |x: f32, height: f32| {
        Body::dynamic(circle(0.5), N::ONE)
            .at(v(x, height))
            .bounce(n(0.5))
    };
    let mut scene = Scene::new(vec![
        floor(),
        entry(4, ball(4.0, 3.5)),
        entry(2, ball(-4.0, 3.5)),
        entry(3, ball(0.0, 6.0)),
    ]);
    scene.settings.report_threshold = n(0.001);
    let mut touching = [false; 5];
    let (mut begins, mut presses, mut ends) = (0, 0, 0);
    for _ in 0..600 {
        let before: Vec<_> = (2..=4).map(|id| scene.body(id).linear.y).collect();
        scene.tick();
        let mut last = None;
        for event in &scene.events {
            assert_eq!(event.a, StableId(1), "the floor has the lesser identity");
            let id = usize::try_from(event.b.0).expect("small id");
            let order = (event.b, event.kind as u8);
            assert!(
                last < Some(order),
                "events out of pair order: {:?}",
                scene.events
            );
            last = Some(order);
            match event.kind {
                ContactEventKind::Begin => {
                    assert!(!touching[id], "a second begin without an end");
                    touching[id] = true;
                    begins += 1;
                }
                ContactEventKind::Pressed => {
                    assert!(touching[id]);
                    presses += 1;
                    let body = scene.body(event.b.0);
                    let exchanged = body.mass()
                        * (body.linear.y
                            - before[id - 2]
                            - scene.settings.gravity.y * scene.settings.tick);
                    assert!(
                        (event.impulse - exchanged).abs() <= exchanged.abs() * n(0.05),
                        "pressed {:?} exchanged {exchanged:?}",
                        event.impulse
                    );
                    assert!((event.normal.y - N::ONE).abs() < n(1e-6) && event.normal.x == N::ZERO);
                }
                ContactEventKind::End => {
                    assert!(touching[id], "an end without a begin");
                    touching[id] = false;
                    ends += 1;
                }
            }
        }
    }
    assert!(begins >= 6 && ends >= 3, "begins {begins}, ends {ends}");
    assert_eq!(begins - ends, 3, "every ball rests on the floor at the end");
    // The balls press each tick until they rest; a pile that sleeps presses nothing (WP12).
    assert!(presses > 60, "presses {presses}");
    assert!(
        (2..=4).all(|id| scene.body(id).is_asleep()),
        "the resting balls sleep"
    );
}

#[test]
fn the_order_bodies_are_added_in_does_not_change_any_body() {
    let mut bodies: Vec<BodyEntry> = vec![floor()];
    for index in 0..40_i32 {
        let x = N::from_i32(index % 8 - 4);
        let y = N::from_i32(index / 8 + 1) * n(1.1);
        let shape = if index % 3 == 0 {
            square(0.4, 0.3)
        } else {
            circle(0.45)
        };
        let body = Body::dynamic(shape, N::ONE)
            .at(thrum_core::profile::Vector { x, y })
            .moving(v(0.5, 0.0))
            .bounce(n(0.3));
        bodies.push(entry(u128::try_from(index + 10).expect("id"), body));
    }
    let mut straight = Scene::new(bodies.clone());
    bodies.reverse();
    bodies.swap(3, 17);
    let mut shuffled = Scene::new(bodies);
    for _ in 0..240 {
        straight.tick();
        shuffled.tick();
        assert_eq!(straight.events, shuffled.events);
    }
    for entry in &straight.bodies {
        assert_eq!(
            entry.body,
            *shuffled.body(entry.id.0),
            "body {:?}",
            entry.id
        );
    }
    assert_eq!(straight.contacts, shuffled.contacts);
}
