//! A grid that is told of each change against a list that looks at every circle.
use thrum_core::profile::{Number as N, Vector, random, random_u64};
use thrum_sim2d::{Circle, MovingCircles, QueryError, Shape};

fn circle(slot: u32, tick: u64) -> Circle {
    let draw = |stream| random(9, tick, u128::from(slot), stream);
    let along = |stream| draw(stream) * N::from_i32(60) - N::from_i32(30);
    // One in eight is larger than a cell.
    let size = if random_u64(9, tick, u128::from(slot), 3).is_multiple_of(8) {
        N::from_i32(5)
    } else {
        N::ONE
    };
    Circle {
        slot,
        centre: Vector {
            x: along(0),
            y: along(1),
        },
        radius: draw(2) * size,
    }
}

fn compare(grid: &MovingCircles, kept: &[Option<Circle>]) {
    grid.check().expect("every circle is in the domain");
    assert_eq!(grid.len(), kept.iter().flatten().count());
    let shapes = (0..6).map(|index| {
        let about = circle(500 + index, 1);
        match index {
            0..4 => Shape::Circle {
                centre: about.centre,
                radius: about.radius * N::from_i32(4),
            },
            4 => Shape::Box {
                minimum: Vector {
                    x: about.centre.x - N::from_i32(7),
                    y: about.centre.y,
                },
                maximum: Vector {
                    x: about.centre.x,
                    y: about.centre.y + N::from_i32(4),
                },
            },
            _ => Shape::Circle {
                centre: Vector::default(),
                radius: N::from_i32(200),
            },
        }
    });
    for shape in shapes {
        let expected: Vec<_> = kept
            .iter()
            .flatten()
            .filter(|circle| shape.intersects(circle))
            .map(|circle| circle.slot)
            .collect();
        let mut found = Vec::new();
        grid.query(shape, |circle| found.push(circle.slot))
            .expect("valid query");
        found.sort_unstable();
        assert_eq!(found, expected, "{shape:?}");
        let mut candidates = Vec::new();
        grid.query_candidates(shape, |circle| candidates.push(circle.slot))
            .expect("valid query");
        candidates.sort_unstable();
        assert!(
            expected
                .iter()
                .all(|slot| candidates.binary_search(slot).is_ok())
        );
        assert!(candidates.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

#[test]
fn a_grid_that_follows_changes_finds_what_a_look_at_every_circle_finds() {
    let mut grid = MovingCircles::new(N::from_i32(2));
    let mut kept: Vec<Option<Circle>> = vec![None; 300];
    let mut built = 0;
    for tick in 0..60 {
        for slot in 0..300_u32 {
            let place = &mut kept[slot as usize];
            match random_u64(5, tick, u128::from(slot), 0) % 16 {
                0 | 1 => *place = Some(circle(slot, tick)),
                2..8 => {
                    if let Some(circle) = place {
                        circle.centre.x = circle.centre.x + random(6, tick, u128::from(slot), 0);
                    }
                }
                8 => {
                    *place = None;
                    grid.take(slot);
                }
                _ => continue,
            }
            if let Some(circle) = *place {
                grid.put(circle);
            }
        }
        built += u32::from(grid.settle());
        compare(&grid, &kept);
    }
    assert!((1..60).contains(&built), "built {built} times");
}

#[test]
fn one_circle_that_moves_among_many_never_builds_the_grid_again() {
    let mut grid = MovingCircles::new(N::from_i32(2));
    for slot in 0..1_000 {
        grid.put(circle(slot, 0));
    }
    assert!(grid.settle());
    for tick in 1..100 {
        grid.put(circle(7, tick));
        assert!(!grid.settle());
    }
}

/// Counts, because a time would say how busy the machine is.
#[test]
fn a_question_looks_at_the_circles_near_it() {
    let mut grid = MovingCircles::new(N::from_i32(2));
    for slot in 0..3_000_u16 {
        let place = |along: u16| N::from_i32(i32::from(along) * 2);
        let centre = Vector {
            x: place(slot % 100),
            y: place(slot / 100),
        };
        grid.put(Circle {
            slot: slot.into(),
            centre,
            radius: N::ONE / N::from_i32(2),
        });
    }
    grid.settle();
    let about = Vector {
        x: N::from_i32(100),
        y: N::from_i32(30),
    };
    let circle = Shape::Circle {
        centre: about,
        radius: N::from_i32(3),
    };
    let square = Shape::Box {
        minimum: about,
        maximum: Vector {
            x: about.x + N::from_i32(6),
            y: about.y + N::ONE,
        },
    };
    for shape in [circle, square] {
        let mut found = 0;
        let looked = grid.query(shape, |_| found += 1).expect("a valid query");
        assert!((found..64).contains(&looked), "{looked} for {found}");
        let mut near = 0;
        let looked = grid
            .query_candidates(shape, |_| near += 1)
            .expect("a valid query");
        assert!((near..64).contains(&looked), "{looked} for {near}");
        assert!(near >= found && found > 1);
    }
}

#[test]
fn a_circle_outside_the_domain_is_told_of_and_kept_until_it_returns() {
    let mut grid = MovingCircles::new(N::from_i32(2));
    let far = Circle {
        centre: Vector {
            x: N::from_i32(i32::MAX),
            y: N::ZERO,
        },
        ..circle(4, 0)
    };
    grid.put(circle(3, 0));
    grid.put(far);
    assert_eq!(grid.check(), Err(QueryError::Body(4)));
    let mut seen = 0;
    grid.each(|_| seen += 1);
    assert_eq!(seen, 2);
    grid.put(circle(4, 0));
    assert_eq!(grid.check(), Ok(()));
    let mut none = MovingCircles::new(N::ZERO);
    assert_eq!(none.check(), Ok(()));
    none.put(circle(0, 0));
    assert_eq!(none.check(), Err(QueryError::CellSize));
}
