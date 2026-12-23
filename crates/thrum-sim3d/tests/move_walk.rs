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

fn person_settings() -> MoveSettings {
    MoveSettings {
        step_height: ratio(81, 256),
        snap_distance: ratio(81, 256),
        slope_limit: ratio(181, 256),
        ..MoveSettings::default()
    }
}

/// One tick of the chain a game writes: gravity, the move with what carries it, and the velocity
/// the move leaves.
fn tick(
    mover: &mut Shape,
    across: Vector3,
    carried: Vector3,
    fall: &mut Number,
    scene: MoveScene<'_>,
) -> MoveResult {
    *fall = *fall - ratio(1, 3);
    let velocity = across + xyz(Number::ZERO, *fall, Number::ZERO);
    let motion = velocity / n(60) + carried;
    let moved = move_shape(*mover, motion, motion, scene, person_settings());
    let moved = moved.expect("a walk");
    *mover = mover.translated(moved.end - moved.legs()[0].start);
    *fall = moved.slide(velocity).y;
    moved
}

/// No walk over open hills ends, whichever way it heads and whichever corner of the grid it
/// begins on or crosses.
#[test]
fn a_walk_over_hills_never_stands_still() {
    // Waves of 16 and 11 cells, a metre high and no steeper than 30 degrees.
    let wave = |at: i32, length: i32| {
        let turn = f64::from(at.rem_euclid(length)) / f64::from(length) * std::f64::consts::TAU;
        #[expect(clippy::cast_possible_truncation, reason = "a height in 256ths")]
        let height = (turn.sin() * 256.0) as i32;
        ratio(height, 256)
    };
    let side = 33;
    let heights = (0..side)
        .flat_map(|z| (0..side).map(move |x| wave(x, 16) * wave(z + 3, 11)))
        .collect();
    let grid = Heightfield::new(side, side, ONE, v(-16, 0, -16), heights).expect("hills");
    let hills = PieceBuilder::default().heightfield(0, grid);
    let level = FixedLevel::assemble(&[hills.expect("hills")]);
    let mut stuck = Vec::new();
    for heading in 0..32 {
        let turn = f64::from(heading) / 32.0 * std::f64::consts::TAU;
        #[expect(clippy::cast_possible_truncation, reason = "a direction in 4096ths")]
        let part = |along: f64| ratio((along * 4096.0) as i32, 4096);
        let way = xyz(part(turn.cos()), Number::ZERO, part(turn.sin()));
        for start in 0..9 {
            let (x, z) = (start % 3 * 3 - 5, start / 3 * 4 - 4);
            let ground = wave(x + 16, 16) * wave(z + 19, 11) + ratio(3, 256);
            let speed = [n(2), n(4), n(8)][(heading + start) as usize % 3];
            let [_, mut mover, _] = movers(xyz(n(x), ground, n(z)));
            let (mut fall, mut gone) = (Number::ZERO, Number::ZERO);
            for step in 0..40 {
                let before = mover;
                let moved = tick(&mut mover, way * speed, ZERO, &mut fall, fixed(&level));
                assert!(moved.resting.floor.is_some(), "{before:?} left the ground");
                let part = (moved.end - moved.legs()[0].start).dot(way) * n(60) / speed;
                gone = gone + part;
                if part < half() && step > 1 {
                    stuck.push((before, way * speed, part));
                }
            }
            assert!(gone > n(37), "from {x}, {z} toward {way:?}: {gone:?} of 40");
        }
    }
    assert!(
        stuck.is_empty(),
        "{} held: {:?}",
        stuck.len(),
        stuck.first()
    );
}

/// A wall just above the step limit is a wall to every rounded walker, at every speed and
/// heading, and a step just below it is climbed.
#[test]
fn the_step_limit_is_measured_from_the_foot_the_walk_began_on() {
    let ways = [(ONE, Number::ZERO), (half(), ratio(7, 8))];
    let ground = piece(0, block(v(0, -1, 0), v(40, 1, 40)));
    // A step of 77/256 is climbed within a limit of 81/256, and one of 85/256 is not.
    for (height, climbs) in [(77, true), (85, false), (128, false)] {
        let top = ratio(height, 256);
        let wall = piece(0, block(xyz(n(2), top - ONE, Number::ZERO), v(1, 1, 40)));
        // The same wall made of triangles, as the side of a drawn cylinder is.
        let corners = [ONE, n(3)].into_iter().flat_map(|x| {
            [Number::ZERO, top]
                .into_iter()
                .flat_map(move |y| [n(-40), n(40)].map(|z| xyz(x, y, z)))
        });
        let faces = [[0, 1, 2], [1, 3, 2], [2, 3, 6], [3, 7, 6]];
        for wall in [wall, mesh(corners.collect(), faces.to_vec())] {
            let level = FixedLevel::assemble(&[ground.clone(), wall]);
            for ((x, z), speed) in ways
                .into_iter()
                .flat_map(|way| [1, 4, 20].map(|at| (way, at)))
            {
                let foot = ratio(3, 256);
                let ball = |radius| sphere(xyz(half() - radius, radius + foot, ZERO.z), radius);
                let [_, person, _] = movers(xyz(Number::ZERO, foot, ZERO.z));
                for mut mover in [person, ball(ratio(1, 4)), ball(half()), ball(n(2))] {
                    let way = xyz(x, ZERO.y, z) * n(speed);
                    let (mut fall, mut highest) = (ZERO.y, ZERO.y);
                    for _ in 0..360 / speed {
                        tick(&mut mover, way, ZERO, &mut fall, fixed(&level));
                        highest = highest.max(moved_foot(mover));
                    }
                    let what = (height, x, speed, mover, highest);
                    assert_eq!(highest > top, climbs, "{what:?}");
                    assert!(climbs || highest < ratio(1, 32), "rolled up: {what:?}");
                }
            }
        }
    }
}

/// A deck that has already moved into the walker's foot lifts it, whether or not the walker adds
/// the deck's own motion, in its middle and at its edge.
#[test]
fn a_rising_deck_keeps_its_rider_on_top() {
    for rise in [ratio(1, 240), ratio(1, 60), ratio(1, 15), ratio(1, 6)] {
        for (carried, at) in [(true, 0), (false, 0), (true, 33), (false, 33)] {
            for mut mover in movers(xyz(ratio(at, 32), ratio(3, 256), Number::ZERO)) {
                let mut fall = Number::ZERO;
                for step in 1..=60 {
                    let top = xyz(Number::ZERO, rise * n(step), Number::ZERO);
                    let deck = block(
                        top - xyz(Number::ZERO, ratio(1, 4), Number::ZERO),
                        xyz(ONE, ratio(1, 4), ONE),
                    );
                    let decks = index(&[deck]);
                    let indexes = [MoveIndex {
                        index: &decks,
                        omit: &[],
                    }];
                    let scene = MoveScene {
                        fixed: None,
                        indexes: &indexes,
                    };
                    let lift = if carried { rise } else { Number::ZERO };
                    let lift = xyz(Number::ZERO, lift, Number::ZERO);
                    let moved = tick(&mut mover, ZERO, lift, &mut fall, scene);
                    let what = (rise, carried, at, step, mover);
                    assert!(moved.resting.floor.is_some(), "{what:?}");
                    let above = moved_foot(mover) - top.y;
                    let least = if at == 0 {
                        ratio(2, 256)
                    } else {
                        -ratio(1, 32)
                    };
                    assert!(
                        above >= least && above <= ratio(5, 256),
                        "{what:?}: {above:?}"
                    );
                }
            }
        }
    }
}
