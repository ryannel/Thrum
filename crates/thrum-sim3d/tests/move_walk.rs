use super::move_support::*;

const STAIR: [i32; 3] = [77, 154, 231];

/// Three stairs of 0.3 m between a low floor and a high one, 0.4 m deep.
fn stairs() -> FixedLevel {
    let mut pieces = vec![piece(0, block(v(-20, -1, 0), v(20, 1, 10)))];
    for (at, height) in STAIR.into_iter().enumerate() {
        let near = ratio(2 * i32::try_from(at).expect("three stairs"), 5);
        let top = ratio(height, 256);
        pieces.push(piece(
            0,
            block(xyz(near + n(10), top - ONE, Number::ZERO), v(10, 1, 10)),
        ));
    }
    FixedLevel::assemble(&pieces)
}

fn movers(foot: Vector3) -> [Shape; 3] {
    let up = |height| foot + xyz(Number::ZERO, height, Number::ZERO);
    [
        sphere(up(ratio(1, 3)), ratio(1, 3)),
        capsule([up(ratio(1, 3)), up(ratio(3, 2))], ratio(1, 3)),
        block(up(ratio(3, 4)), xyz(ratio(1, 3), ratio(3, 4), ratio(1, 3))),
    ]
}

/// Every shape walks up and down the stairs at every speed without leaving the floor.
#[test]
fn walkers_climb_and_descend_stairs_without_a_hop() {
    let level = stairs();
    let settings = MoveSettings {
        step_height: ratio(81, 256),
        snap_distance: ratio(81, 256),
        slope_limit: ratio(181, 256),
        ..MoveSettings::default()
    };
    let tick = Number::ONE / n(60);
    let fall = xyz(Number::ZERO, -ratio(1, 3), Number::ZERO);
    let top = ratio(STAIR[2], 256);
    for (from, direction) in [(ratio(-1, 2), ONE), (n(2), -ONE)] {
        let height = if direction > Number::ZERO {
            Number::ZERO
        } else {
            top
        };
        for speed in [ratio(1, 2), n(2), n(5), n(12)] {
            for mut mover in movers(xyz(from, height + ratio(1, 64), Number::ZERO)) {
                let mut velocity = ZERO;
                let mut travelled = Number::ZERO;
                while travelled < ratio(5, 2) {
                    travelled = travelled + speed * tick;
                    velocity = xyz(speed * direction, velocity.y, Number::ZERO) + fall;
                    let moved = move_shape(
                        mover,
                        velocity * tick,
                        velocity,
                        MoveScene {
                            fixed: Some((&level, 1)),
                            indexes: &[],
                        },
                        settings,
                    )
                    .expect("valid fixture");
                    assert!(
                        moved.resting.floor.is_some(),
                        "{mover:?} at {speed:?} left the floor: {:?}",
                        moved.legs()
                    );
                    mover = mover.translated(moved.end - moved.legs()[0].start);
                    velocity = moved.slide(velocity);
                    assert_eq!(velocity.y, Number::ZERO, "{mover:?} hopped at {speed:?}");
                }
                let rise = moved_foot(mover);
                let expected = if direction > Number::ZERO {
                    top
                } else {
                    Number::ZERO
                };
                close(rise, expected + ratio(3, 256), ratio(1, 32));
            }
        }
    }
}

fn moved_foot(mover: Shape) -> Number {
    match mover {
        Shape::Sphere { center, radius } => center.y - radius,
        Shape::Capsule { ends, radius } => ends[0].y - radius,
        Shape::Cuboid { center, half_edges } => center.y - half_edges[1].y,
        Shape::Triangle { .. } => panic!("no triangle walks"),
    }
}

/// A floor takes a fall away, a wall takes the push, and neither adds a rise.
#[test]
fn slide_stops_velocity_at_contacts_and_never_lifts() {
    let level = FixedLevel::assemble(&[
        piece(0, block(v(0, -1, 0), v(20, 1, 10))),
        piece(0, block(v(2, 1, 0), v(1, 1, 10))),
    ]);
    let moved = run(
        cube(
            xyz(half() - ratio(1, 64), half() + ratio(3, 256), Number::ZERO),
            half(),
        ),
        v(1, -1, 0),
        &level,
        MoveSettings::default(),
    );
    assert!(moved.resting.floor.is_some() && moved.resting.wall.is_some());
    assert_eq!(moved.slide(v(3, -4, 2)), v(0, 0, 2));
    assert_eq!(moved.slide(v(-3, 4, 2)), v(-3, 4, 2));
}

/// A walker put down at the height of the ground, whose foot dips into a slope, sets off over it
/// as freely as one that fell and came to rest there.
#[test]
fn a_walker_on_a_hill_sets_off_up_and_down_it() {
    let settings = MoveSettings {
        step_height: ratio(81, 256),
        snap_distance: ratio(81, 256),
        slope_limit: ratio(181, 256),
        ..MoveSettings::default()
    };
    let mut stuck = Vec::new();
    for height in 1..=3 {
        let hill = [0, height, height, 0].repeat(4).into_iter().map(n);
        let grid = Heightfield::new(4, 4, n(4), v(-6, 0, -6), hill.collect()).expect("a hill");
        let hill = PieceBuilder::default().heightfield(0, grid);
        let level = FixedLevel::assemble(&[hill.expect("a hill")]);
        let step = |mover: Shape, across: Number| {
            let motion = xyz(across, ratio(-1, 180), Number::ZERO);
            let moved = move_shape(mover, motion, motion * n(60), fixed(&level), settings);
            let moved = moved.expect("a walk");
            let gone = moved
                .legs()
                .first()
                .map_or(ZERO, |leg| moved.end - leg.start);
            (mover.translated(gone), gone)
        };
        for at in 0..48 {
            let along = ratio(at + 14, 16);
            let ground = along * ratio(height, 4) + ratio(3, 256);
            for drop in [Number::ZERO, ratio(1, 2)] {
                let foot = xyz(n(-6) + along, ground + drop, ratio(at % 9, 3));
                let [ball, person, _] = movers(foot);
                for mut mover in [ball, person] {
                    for _ in 0..if drop > Number::ZERO { 100 } else { 0 } {
                        mover = step(mover, Number::ZERO).0;
                    }
                    for across in [ratio(1, 12), ratio(-1, 12), ratio(1, 120)] {
                        let (mut walker, mut gone) = (mover, Number::ZERO);
                        for _ in 0..8 {
                            let next = step(walker, across);
                            walker = next.0;
                            gone = gone + next.1.x;
                        }
                        // Climbing out of the slope costs a little once, and nothing after.
                        if (gone - across * n(8)).abs() > ratio(1, 32) {
                            stuck.push((height, drop, mover, across, gone));
                        }
                    }
                }
            }
        }
    }
    assert!(
        stuck.is_empty(),
        "{} stuck: {:?}",
        stuck.len(),
        stuck.first()
    );
}
