//! What stands on a moving floor, whose top is at zero.
use super::{Scene, circle, entry, n, square, v};
use thrum_core::profile::{
    Number as N, StateBytes, StateDecode, StateEncode, StateReader, Vector, normalize_turn,
    rotate_vector,
};
use thrum_sim2d::bodies::Body;

const BALL: u128 = 2;
const DECK: u128 = 1;

fn on_deck(change: impl Fn(Body) -> Body) -> Scene {
    let ball = Body::dynamic(circle(0.5), N::ONE).at(v(0.0, 0.5));
    let deck = Body::kinematic(square(10.0, 0.5)).at(v(0.0, -0.5));
    let mut scene = Scene::new(vec![entry(DECK, deck), entry(BALL, change(ball))]);
    drive(&mut scene, 10, |_| N::ZERO);
    scene
}

fn drive(scene: &mut Scene, ticks: u32, speed: impl Fn(u32) -> N) {
    for tick in 0..ticks {
        body_mut(scene, DECK).linear.x = speed(tick);
        scene.tick();
    }
}

fn body_mut(scene: &mut Scene, id: u128) -> &mut Body {
    let mut bodies = scene.bodies.iter_mut();
    &mut bodies.find(|entry| entry.id.0 == id).expect("a body").body
}

fn off(scene: &Scene) -> N {
    scene.body(BALL).position.x - scene.body(DECK).position.x
}

/// Four metres to each side in ten seconds.
fn swing(tick: u32) -> N {
    let tick = N::from_i32(tick.cast_signed());
    rotate_vector(normalize_turn(tick / n(600.0)), v(1.0, 0.0)).y * n(2.513)
}

#[test]
fn a_ball_rides_a_deck_that_swings() {
    let mut scene = on_deck(|ball| ball);
    drive(&mut scene, 600, swing);
    assert!(off(&scene).abs() < n(0.02), "it slipped {:?}", off(&scene));
    assert!(scene.body(BALL).angular.abs() < n(0.05));
}

#[test]
fn a_ball_that_rolls_free_keeps_a_third_of_its_decks_speed() {
    let mut scene = on_deck(|mut ball| {
        ball.rolls_free = true;
        ball
    });
    drive(&mut scene, 60, |_| n(2.1));
    let speed = scene.body(BALL).linear.x;
    assert!((speed - n(0.7)).abs() < n(0.01), "{speed:?}");
}

#[test]
fn a_ball_rolls_on_a_moving_deck_as_on_one_that_stands() {
    for damping in [0.0, 0.8] {
        let rolls = |deck: fn(u32) -> N| {
            let mut scene = on_deck(|mut ball| {
                ball.linear_damping = n(damping);
                ball
            });
            let ball = body_mut(&mut scene, BALL);
            (ball.linear.x, ball.angular) = (n(2.0), n(-4.0));
            drive(&mut scene, 120, deck);
            off(&scene)
        };
        let (still, moving) = (rolls(|_| N::ZERO), rolls(swing));
        assert!((still - moving).abs() < n(0.03), "{moving:?} for {still:?}");
    }
}

#[test]
fn a_wall_on_a_ferrys_way_holds_a_ball_as_it_holds_a_box() {
    for shape in [circle(0.5), square(0.5, 0.5)] {
        let thing = Body::dynamic(shape, N::ONE).at(v(0.0, 0.5));
        let deck = Body::kinematic(square(20.0, 0.5)).at(v(0.0, -0.5));
        let wall = Body::fixed(square(0.5, 0.5)).at(v(6.0, 0.8));
        let mut scene = Scene::new(vec![entry(DECK, deck), entry(BALL, thing), entry(3, wall)]);
        // As a rule moves it by `5 - cos * 5` over eight seconds: 3.93 units a second at most.
        for tick in 0..480_u32 {
            let round = normalize_turn(N::from_i32(tick.cast_signed()) / n(480.0));
            let speed = rotate_vector(round, v(1.0, 0.0)).y * n(3.927);
            drive(&mut scene, 1, |_| speed);
            assert!(scene.body(BALL).linear.x.abs() < n(4.0), "at {tick}");
        }
        // The wall takes five of its ten units of the way there, and none of the way back.
        let end = scene.body(BALL);
        assert!((end.position.x + n(5.0)).abs() < n(0.15), "{end:?}");
        assert!(end.linear.x.abs() < n(0.1), "it goes on: {end:?}");
    }
}

#[test]
fn a_platform_that_slows_under_a_held_ball_leaves_it_there() {
    let mut scene = on_deck(|ball| ball);
    let wall = Body::fixed(square(0.5, 0.5)).at(v(1.0, 0.8));
    scene.bodies.push(entry(3, wall));
    drive(&mut scene, 300, |tick| {
        let slowed = n(1.0 / 30.0) * N::from_i32(tick.clamp(120, 180).cast_signed() - 120);
        n(2.0) - slowed
    });
    let ball = scene.body(BALL);
    assert!(ball.position.x.abs() < n(0.05), "{ball:?}");
    assert!(ball.linear.x.abs() < n(0.1), "{ball:?}");
}

#[test]
fn a_ball_says_how_fast_its_floor_goes_and_is_written_as_before_without_one() {
    let bytes = |body: &Body| {
        let mut bytes = StateBytes::new(1_024);
        bytes.record(|digest| body.encode(digest));
        bytes.into_bytes().expect("bytes")
    };
    let mut scene = on_deck(|ball| ball);
    let plain = bytes(scene.body(BALL)).len();
    assert_eq!(scene.body(BALL).rides, Vector::default());
    drive(&mut scene, 20, |_| n(1.5));
    let mut ball = *scene.body(BALL);
    ball.rolls_free = true;
    assert_eq!(ball.rides, v(1.5, 0.0));
    let mut deck = *scene.body(DECK);
    deck.went = Some((v(1.0, 2.0), n(3.0)));
    assert_eq!(bytes(&ball).len(), plain + 8);
    for body in [ball, deck] {
        let written = bytes(&body);
        let mut reader = StateReader::new(&written, 1_024).expect("a reader");
        assert_eq!(Body::decode(&mut reader).expect("a body"), body);
    }
}
