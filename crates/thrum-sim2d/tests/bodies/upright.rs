//! WP13.1 (6): an upright body keeps its turn; the same body without upright turns.
use super::{Scene, entry, floor, n, turn, v};
use thrum_core::profile::Number as N;
use thrum_sim2d::bodies::{Body, BodyShape};

/// A standing capsule (its own axis turned upright), pushed at its top for half a second
/// and then struck off its centre by a fast ball.
fn pushed_and_struck(upright: bool) -> Scene {
    let capsule = BodyShape::Capsule {
        half_length: n(0.5),
        radius: n(0.4),
    };
    let mut body = Body::dynamic(capsule, N::ONE)
        .at(v(0.0, 0.9))
        .turned(turn(0.0, 1.0))
        .with_friction(n(0.9));
    if upright {
        body = body.upright();
    }
    Scene::new(vec![floor(), entry(2, body)])
}

fn run(upright: bool) -> (Body, Body) {
    let mut scene = pushed_and_struck(upright);
    let start = *scene.body(2);
    for tick in 0..120 {
        if tick < 30 {
            let top = scene.body(2).position;
            let at = thrum_core::profile::Vector {
                x: top.x,
                y: top.y + n(0.8),
            };
            let body = &mut scene.bodies[1].body;
            body.apply_force_at(v(30.0, 0.0), at);
        }
        if tick == 40 {
            let at = scene.body(2).position;
            scene.bodies.push(entry(
                3,
                Body::dynamic(BodyShape::Circle { radius: n(0.2) }, N::from_i32(4))
                    .at(thrum_core::profile::Vector {
                        x: at.x - n(2.0),
                        y: at.y + n(0.6),
                    })
                    .moving(v(25.0, 0.0)),
            ));
        }
        scene.tick();
    }
    (start, *scene.body(2))
}

#[test]
fn an_upright_capsule_keeps_its_turn_and_a_free_one_tips() {
    let (start, end) = run(true);
    assert!(end.is_upright());
    assert_eq!(
        (end.rotation.cos.to_bits(), end.rotation.sin.to_bits()),
        (start.rotation.cos.to_bits(), start.rotation.sin.to_bits()),
        "an upright body keeps its turn bit for bit"
    );
    assert_eq!(end.angular, N::ZERO);
    assert!(
        end.position.x > n(0.5),
        "the push moved it: {:?}",
        end.position
    );
    let (start, free) = run(false);
    let tipped = (free.rotation.cos - start.rotation.cos).abs()
        + (free.rotation.sin - start.rotation.sin).abs();
    assert!(
        tipped > n(0.1),
        "the same capsule without upright turns: {tipped:?}"
    );
}
