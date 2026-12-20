//! WP12.1 (5) and (7): a circle, a box, a capsule and a convex polygon of eight points
//! each rest on, bounce off and slide along each of the four, sinking no more than 0.02
//! units at rest; a polygon that is not convex, or has more than eight points, is refused
//! by name when its body is made.
use super::{Material, Run, at, floors, i, movers, n, pair};
use thrum_core::profile::Number as N;
use thrum_sim2d::bodies::{BodyShape, ContactEventKind, ShapeError};

fn each_pair(mut judge: impl FnMut(&str, Run)) {
    for (floor_name, floor) in floors(N::ZERO) {
        for (name, shape, bottom) in movers() {
            let label = format!("{name} on the {floor_name}");
            judge(
                &label,
                Run::new(pair(floor, shape, bottom, n(0.05), MATERIAL)),
            );
        }
    }
}

const MATERIAL: Material = Material {
    bounce: N::ZERO,
    friction: N::literal(0.6),
    sideways: N::ZERO,
};

#[test]
fn every_shape_rests_on_every_shape_without_sinking() {
    each_pair(|label, mut run| {
        let mut deepest = N::ZERO;
        for tick in 1..=240 {
            run.tick();
            if tick > 120 {
                deepest = deepest.max(run.scene.stats().deepest);
            }
        }
        assert!(deepest <= n(0.02), "{label} sank {deepest:?}");
        let body = run.body(2);
        assert!(
            body.position.x.abs() < n(0.05),
            "{label} did not rest in place"
        );
        assert!(body.position.y > N::ZERO, "{label} fell through");
        assert!(body.is_asleep(), "{label} did not come to rest");
    });
}

#[test]
fn every_shape_bounces_off_every_shape() {
    for (floor_name, floor) in floors(N::ZERO) {
        for (name, shape, bottom) in movers() {
            let material = Material {
                bounce: n(0.8),
                ..MATERIAL
            };
            let mut run = Run::new(pair(floor, shape, bottom, i(2), material));
            let mut hit = None;
            let mut risen = N::ZERO;
            for _ in 0..120 {
                run.tick();
                if hit.is_none()
                    && run
                        .scene
                        .events
                        .iter()
                        .any(|event| event.kind == ContactEventKind::Begin)
                {
                    hit = Some(run.body(2).position.y);
                }
                if let Some(low) = hit {
                    risen = risen.max(run.body(2).position.y - low);
                }
            }
            assert!(hit.is_some(), "{name} never met the {floor_name}");
            assert!(risen > n(0.5), "{name} rose {risen:?} off the {floor_name}");
        }
    }
}

#[test]
fn every_shape_slides_along_every_shape() {
    for (floor_name, floor) in floors(N::ZERO) {
        for (name, shape, bottom) in movers() {
            let material = Material {
                bounce: N::ZERO,
                friction: n(0.1),
                sideways: i(2),
            };
            let mut run = Run::new(pair(floor, shape, bottom, n(0.001), material));
            let mut ended = false;
            let mut deepest = N::ZERO;
            for tick in 1..=30 {
                run.tick();
                ended |= tick > 5
                    && run
                        .scene
                        .events
                        .iter()
                        .any(|event| event.kind == ContactEventKind::End);
                deepest = deepest.max(run.scene.stats().deepest);
            }
            let body = run.body(2);
            assert!(
                body.position.x > n(0.4),
                "{name} did not slide along the {floor_name}"
            );
            assert!(!ended, "{name} left the {floor_name}");
            assert!(
                deepest <= n(0.02),
                "{name} sank {deepest:?} into the {floor_name}"
            );
            assert!(
                run.scene.contacts.touching() == 1,
                "{name} is not on the {floor_name}"
            );
        }
    }
}

#[test]
fn a_polygon_that_is_not_convex_or_has_more_than_eight_points_is_refused() {
    let dented = [
        at(i(0), i(0)),
        at(i(2), i(0)),
        at(i(1), n(0.5)),
        at(i(2), i(2)),
        at(i(0), i(2)),
    ];
    assert_eq!(BodyShape::polygon(&dented), Err(ShapeError::NotConvex));
    let star = [
        at(i(0), i(2)),
        at(n(1.2), n(-1.6)),
        at(n(-1.9), n(0.6)),
        at(n(1.9), n(0.6)),
        at(n(-1.2), n(-1.6)),
    ];
    assert_eq!(BodyShape::polygon(&star), Err(ShapeError::NotConvex));
    let line = [at(i(0), i(0)), at(i(1), i(0)), at(i(2), i(0))];
    assert_eq!(BodyShape::polygon(&line), Err(ShapeError::NotConvex));
    let nine: Vec<_> = (0..9).map(|k| at(i(k), i(k * k))).collect();
    let refused = BodyShape::polygon(&nine);
    assert_eq!(refused, Err(ShapeError::TooManyPoints(9)));
    assert_eq!(
        refused.expect_err("refused").to_string(),
        "a polygon has at most 8 points, not 9"
    );
    assert_eq!(
        ShapeError::NotConvex.to_string(),
        "a polygon's points are not convex"
    );
    // Clockwise points are accepted, turned anticlockwise and centred.
    let square = BodyShape::polygon(&[
        at(i(0), i(0)),
        at(i(0), i(2)),
        at(i(2), i(2)),
        at(i(2), i(0)),
    ])
    .expect("a clockwise square");
    let BodyShape::Polygon(polygon) = square else {
        panic!("a polygon")
    };
    assert_eq!(
        polygon.points(),
        [
            at(i(1), i(-1)),
            at(i(1), i(1)),
            at(i(-1), i(1)),
            at(i(-1), i(-1))
        ]
    );
}
