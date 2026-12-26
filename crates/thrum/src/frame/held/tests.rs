use super::*;

fn view(fov: f32) -> View {
    View {
        eye: [3.0, 1.6, -40.0],
        rotation: Quat::from_euler(EulerRot::YXZ, 2.2, -0.7, 0.1),
        fov,
        near: 0.02,
        bend: 0.0,
    }
}

fn hold(at: [f32; 3]) -> Hold {
    Hold {
        at,
        turn: [0.0; 3],
        fov: 50.0,
        sway: 1.0,
        pivot: [0.0; 3],
    }
}

/// A point in the axes of a view.
fn seen(view: View, point: [f32; 3]) -> Point {
    view.rotation.conjugate() * (Point::from_array(point) - Point::from_array(view.eye))
}

#[test]
fn a_held_thing_is_drawn_near_the_eye_where_its_own_field_of_view_shows_it() {
    for world in [30.0, 50.0, 70.0, 90.0, 150.0] {
        for own in [30.0, 50.0, 80.0] {
            let view = view(world);
            let shrink = Shrink::new(view, own);
            // The far corners of a gun that reaches 1.2 m from the eye.
            for corner in [[0.4, -0.3, -1.09], [-0.7, 0.5, -0.83], [0.0, 0.0, -1.2]] {
                let corner = Point::from_array(corner);
                let at = (Point::from_array(view.eye) + view.rotation * corner).to_array();
                let drawn = seen(view, shrink.point(at));
                assert!(drawn.length() <= 0.3001, "{world} {own}: {drawn}");
                let on_screen =
                    |at: Point, fov: f32| at.truncate() / -at.z / (fov.to_radians() * 0.5).tan();
                let (got, want) = (on_screen(drawn, world), on_screen(corner, own));
                assert!(
                    got.distance(want) < 1e-3,
                    "{world} {own}: {got}, not {want}"
                );
                let out = seen(view, shrink.seen(at));
                assert!(
                    (out.z - corner.z).abs() < 1e-3,
                    "at its own distance: {out}"
                );
                assert!(on_screen(out, world).distance(want) < 1e-3);
                let lamp = seen(view, shrink.lamp(at));
                let (aside, held) = (lamp.truncate(), out.truncate());
                assert!(lamp.length() <= 0.3001, "in reach of the eye: {lamp}");
                assert!(
                    aside.distance(held.clamp_length_max(0.225)) < 1e-3,
                    "as far to the side as it can: {lamp} for {out}"
                );
            }
            assert!(shrink.near() <= 0.005, "2 cm ahead still shows");
        }
    }
}

#[test]
fn a_pivot_stays_where_it_is_while_the_thing_turns_and_kicks() {
    let hand = Hand {
        view: view(60.0),
        sway: Swayed::default(),
    };
    let butt = [0.0, -0.04, 0.3];
    let place = |turn: [f32; 3], up: f32| {
        let mut kicks = crate::frame::kick::Kicks::default();
        kicks.nudge(&crate::Kick::up(up));
        let hold = Hold {
            turn,
            pivot: butt,
            ..hold([0.1, -0.1, -0.5])
        };
        let pose = hand.pose(&hold, kicks.settle(0.0).unwrap_or_default(), 2.0);
        let [x, y, z] = butt.map(|axis| axis * 2.0);
        let away = pose.rotation.rotate(vec3(x, y, z)).f32();
        let at = std::array::from_fn(|axis| pose.position[axis] + away[axis]);
        (seen(hand.view, at), pose.rotation.forward().f32())
    };
    let (still, ahead) = place([0.0; 3], 0.0);
    assert!(Point::from_array(ahead).distance(hand.view.rotation * Point::NEG_Z) < 1e-5);
    for (turn, up) in [
        ([10.0, 0.0, 0.0], 0.0),
        ([0.0, 90.0, 30.0], 0.0),
        ([0.0; 3], 25.0),
    ] {
        assert!(place(turn, up).0.distance(still) < 1e-5, "{turn:?} {up}");
    }
    let (_, up) = place([0.0; 3], 25.0);
    assert!(up[1] > ahead[1], "a kick up lifts the front");
}

/// Walk and turn for a second at a picture rate, and give the sway at every tenth of it.
fn walk(rate: u16, turning: f32, speed: f32) -> Vec<Swayed> {
    let mut sway = Sway::default();
    let at = |time: f32| View {
        eye: [speed * time, 1.6, 0.0],
        rotation: Quat::from_rotation_y((turning * time).to_radians()),
        ..view(60.0)
    };
    let dt = 1.0 / f32::from(rate);
    sway.go_on(at(0.0), 0.0, 0.0, true);
    let pictures = (1..=rate).map(|picture| {
        let time = f32::from(picture) * dt;
        sway.go_on(at(time), f64::from(time), dt, false)
    });
    let step = usize::from(rate / 10);
    pictures.skip(step - 1).step_by(step).collect()
}

#[test]
fn a_hand_trails_a_turn_and_swings_with_the_steps_alike_at_any_picture_rate() {
    for (turning, speed) in [(90.0, 3.0), (-200.0, 0.0), (0.0, 5.0)] {
        let (slow, fast) = (walk(30, turning, speed), walk(120, turning, speed));
        for (slow, fast) in slow.iter().zip(&fast) {
            assert!(slow.lag.distance(fast.lag) < 1e-4, "{slow:?} {fast:?}");
            // How far steps are felt is judged once a picture.
            assert!(
                slow.offset.distance(fast.offset) < 5e-4,
                "{slow:?} {fast:?}"
            );
        }
        let last = fast.last().expect("a second");
        assert!(last.lag.x * turning <= 0.0, "it comes after: {last:?}");
        let behind = last.lag.x.abs().to_degrees();
        let wanted = (turning.abs() * 2.0 * 0.08 / 5.8).min(4.0);
        assert!((behind - wanted).abs() < 0.02, "{behind}, not {wanted}");
        let felt = fast.iter().any(|sway| sway.offset.x.abs() > 0.004);
        assert_eq!(felt, speed > 0.0);
    }
    // Nobody feels steps in a car.
    assert!(
        walk(60, 0.0, 20.0)
            .iter()
            .all(|sway| sway.offset.x.abs() < 1e-4)
    );
}

#[test]
fn a_cut_starts_the_sway_afresh() {
    let mut sway = Sway::default();
    let turned = |turn: f32| View {
        rotation: Quat::from_rotation_y(turn),
        ..view(60.0)
    };
    sway.go_on(turned(0.0), 0.0, 0.0, true);
    assert!(sway.go_on(turned(1.0), 0.0, 0.016, false).lag.x < -0.05);
    let cut = sway.go_on(turned(-2.0), 0.0, 0.016, true);
    assert_eq!(cut.lag, Vec2::ZERO);
    // Round the seam at half a circle is a small turn.
    sway.go_on(turned(3.1), 0.0, 0.0, true);
    assert!(sway.go_on(turned(-3.1), 0.0, 0.016, false).lag.length() < 0.09);
}
