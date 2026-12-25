//! A cloth on a wearer made of a few limbs: it hangs, settles, follows and stays out.
use thrum_core::profile::{Digest, Number, Vector, normalize_turn, rotate_vector};
use thrum_deformables::{
    Cloth, FULL_PACE, Fabric, Length, Limb, Net, NetError, NetParts, Share, Wearer, Went,
};
use thrum_sim3d::Vector3;

const REACH: Number = Number::literal(0.02);

fn n(value: f32) -> Number {
    Number::literal(value)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn dt() -> Number {
    Number::ONE / Number::from_i32(60)
}

fn far(a: Vector3, b: Vector3) -> Number {
    (a - b).length()
}

/// A leg this share of a turn from straight down, towards the sheet.
fn swung(turn: Number) -> Limb {
    let hip = v(0.0, 1.0, 0.0);
    let down = Vector {
        x: Number::ONE,
        y: Number::ZERO,
    };
    let to = rotate_vector(normalize_turn(turn), down);
    Limb {
        ends: [hip, hip - Vector3::new(Number::ZERO, to.x, to.y) * n(0.45)],
        radii: [n(0.09), n(0.06)],
    }
}

/// How high a wave is after this share of its length.
fn wave(turn: Number) -> Number {
    let ahead = Vector {
        x: Number::ONE,
        y: Number::ZERO,
    };
    rotate_vector(normalize_turn(turn), ahead).y
}

const ACROSS: u32 = 6;
const DOWN: u32 = 9;
/// How far apart the points of the sheet are.
const GAP: Number = Number::literal(0.06);

fn count(value: u32) -> Number {
    Number::from_i32(i32::try_from(value).expect("a small count"))
}

/// A sheet that hangs behind a body, held along its top.
fn sheet(limbs: usize) -> NetParts {
    let at = |down: u32, across: u32| down * ACROSS + across;
    let rest: Vec<_> = (0..DOWN)
        .flat_map(|down| (0..ACROSS).map(move |across| (count(down), count(across))))
        .map(|(down, across)| {
            v(0.0, 1.4, -0.2) + Vector3::new((across - n(2.5)) * GAP, -down * GAP, Number::ZERO)
        })
        .collect();
    let between = |points: [u32; 2], bends| Length {
        points,
        rest: (rest[points[0] as usize] - rest[points[1] as usize]).length(),
        bends,
    };
    let (mut faces, mut threads, mut bends) = (Vec::new(), Vec::new(), Vec::new());
    for down in 0..DOWN {
        for across in 0..ACROSS {
            let here = at(down, across);
            if across + 1 < ACROSS {
                threads.push(between([here, here + 1], false));
            }
            if down + 1 < DOWN {
                threads.push(between([here, here + ACROSS], false));
            }
            if across + 1 < ACROSS && down + 1 < DOWN {
                threads.push(between([here, here + ACROSS + 1], false));
                bends.push(between([here + 1, here + ACROSS], true));
                faces.push([here, here + ACROSS + 1, here + ACROSS]);
                faces.push([here, here + 1, here + ACROSS + 1]);
            }
        }
    }
    let leashes = (ACROSS..DOWN * ACROSS).map(|point| Length {
        points: [point, point % ACROSS],
        rest: count(point / ACROSS) * GAP,
        bends: false,
    });
    NetParts {
        leashes: leashes.collect(),
        lengths: threads.into_iter().chain(bends).collect(),
        faces,
        held: (0..ACROSS).collect(),
        room: vec![Number::ZERO; limbs * rest.len()],
        rest,
    }
}

fn held(net: &Net) -> Vec<Vector3> {
    let rest = net.rest();
    net.held()
        .iter()
        .map(|&point| rest[point as usize])
        .collect()
}

fn standing<'a>(limbs: &'a [Limb], held: &'a [Vector3]) -> Wearer<'a> {
    Wearer {
        went: Went::NOWHERE,
        limbs,
        held,
        reach: REACH,
        wind: Vector3::ZERO,
        floor: None,
    }
}

fn digest(cloth: &Cloth) -> u64 {
    let mut digest = Digest::default();
    cloth.digest(&mut digest);
    digest.finish()
}

/// How fast the fastest point goes.
fn fastest(cloth: &Cloth) -> Number {
    let speeds = cloth.speeds().iter();
    speeds.fold(Number::ZERO, |most, speed| most.max(speed.length()))
}

#[test]
fn it_hangs_from_what_is_held_and_comes_to_rest() {
    let net = Net::new(sheet(0), Number::ONE).expect("a net");
    let held = held(&net);
    let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &standing(&[], &held));
    let blown = Wearer {
        wind: v(0.5, 0.0, -4.0),
        ..standing(&[], &held)
    };
    for _ in 0..60 {
        cloth.step(&net, &Fabric::WOOL, &blown, dt(), FULL_PACE);
    }
    let hem = (DOWN - 1) * ACROSS + 2;
    let out = cloth.places()[hem as usize].z;
    assert!(out < n(-0.24), "the wind lifts it: {out:?}");
    for _ in 0..600 {
        cloth.step(&net, &Fabric::WOOL, &standing(&[], &held), dt(), FULL_PACE);
    }
    let speed = fastest(&cloth);
    assert!(speed < n(0.001), "it still goes at {speed:?}");
    for (&at, &rest) in cloth.places().iter().zip(net.rest()) {
        assert!(far(at, rest) < n(0.02), "{at:?} hung at {rest:?}");
    }
    assert!(cloth.stretches(&net).all(|by| by < n(0.01)));
    for (&point, &at) in net.held().iter().zip(&held) {
        assert_eq!(cloth.places()[point as usize], at);
    }
}

#[test]
fn a_leg_that_kicks_through_it_pushes_it_out_and_shows_nowhere() {
    let net = Net::new(sheet(1), Number::ONE).expect("a net");
    let held = held(&net);
    let still = [swung(Number::ZERO)];
    let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &standing(&still, &held));
    let mut worst = Number::ZERO;
    let mut pushed = Number::ZERO;
    for tick in 0..90 {
        // A kick of a sixth of a turn backward and back in a fifth of a second.
        let kick = wave(Number::from_i32(tick) / n(24.0)).max(Number::ZERO);
        let limbs = [swung(kick * n(0.175))];
        cloth.step(
            &net,
            &Fabric::WOOL,
            &standing(&limbs, &held),
            dt(),
            FULL_PACE,
        );
        for (point, &at) in (0..).zip(cloth.places()) {
            if !net.held().contains(&point) {
                worst = worst.max(limbs[0].touch(at).deep);
                pushed = pushed.min(at.z);
            }
        }
    }
    assert!(pushed < n(-0.35), "nothing moved it: {pushed:?}");
    assert!(worst < n(0.004), "a point is {worst:?} m inside the leg");
}

/// Somebody who is at 5 m/s at once, and stops at once, feels gentler to the cloth than it is.
#[test]
fn it_streams_and_never_flies_over_a_wearer_who_starts_harder_than_people_can() {
    let net = Net::new(sheet(0), Number::ONE).expect("a net");
    let held = held(&net);
    let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &standing(&[], &held));
    let mut highest = [Number::ZERO; 2];
    for tick in 0..240_u16 {
        let runs = (30..150).contains(&tick);
        let wearer = Wearer {
            went: Went {
                by: v(0.0, 0.0, if runs { 5.0 } else { 0.0 }) * dt(),
                ..Went::NOWHERE
            },
            ..standing(&[], &held)
        };
        cloth.step(&net, &Fabric::WOOL, &wearer, dt(), FULL_PACE);
        let hem = &cloth.places()[((DOWN - 1) * ACROSS) as usize..];
        let hem = hem.iter().fold(Number::ZERO, |most, at| most.max(at.y));
        let most = &mut highest[usize::from(!runs)];
        *most = most.max(hem);
        if tick == 149 {
            // The hem hung at 0.92, below what holds it at 1.4.
            assert!((n(0.97)..n(1.2)).contains(&hem), "it streams at {hem:?}");
        }
    }
    assert!(
        highest.iter().all(|&y| y < n(1.3)),
        "the hem rose to {highest:?}"
    );
}

#[test]
fn it_goes_along_whole_with_a_wearer_who_is_put_elsewhere() {
    let net = Net::new(sheet(0), Number::ONE).expect("a net");
    let held = held(&net);
    let blown = Wearer {
        wind: v(0.0, 0.0, -3.0),
        ..standing(&[], &held)
    };
    let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &blown);
    for _ in 0..20 {
        cloth.step(&net, &Fabric::WOOL, &blown, dt(), FULL_PACE);
    }
    let before = cloth.clone();
    // A quarter turn, a hundred metres off.
    let turned = |of: Vector3| Vector3::new(of.z, of.y, -of.x);
    let there: Vec<_> = held.iter().map(|&at| turned(at)).collect();
    let put = Wearer {
        went: Went {
            by: v(100.0, 0.0, 0.0),
            turned: [Number::ONE, Number::ZERO],
            put: true,
        },
        held: &there,
        ..blown
    };
    cloth.step(&net, &Fabric::WOOL, &put, dt(), FULL_PACE);
    for (&now, &was) in cloth.places().iter().zip(before.places()) {
        assert!(far(now, turned(was)) < n(1e-5));
    }
    for (&now, &was) in cloth.speeds().iter().zip(before.speeds()) {
        assert!(far(now, turned(was)) < n(1e-5));
    }
}

#[test]
fn a_frame_carries_what_is_drawn_round_a_point() {
    let net = Net::new(sheet(0), n(0.01)).expect("a net in centimetres");
    // The file's own cloth, a quarter turn round, half as large again and moved.
    let there = |of: Vector3| Vector3::new(of.z, of.y, -of.x) * n(0.015) + v(3.0, 1.0, 0.0);
    let places: Vec<_> = net.rest().iter().map(|&at| there(at)).collect();
    let held: Vec<_> = net.held().iter().map(|&p| places[p as usize]).collect();
    let cloth = Cloth::new(&net, &places, Vector3::ZERO, &standing(&[], &held));
    let mut frames = Vec::new();
    cloth.frames(&net, Number::ONE, &mut frames);
    for (frame, &rest) in frames.iter().zip(net.rest()) {
        // Along the cloth, off it by a hair and at the point itself.
        for (off, near) in [(v(0.0, 0.0, 0.0), n(1e-5)), (v(0.05, -0.05, 0.0), n(1e-4))] {
            let at = rest + off;
            let row = |[a, b, c, d]: [Number; 4]| a * at.x + b * at.y + c * at.z + d;
            let [x, y, z] = frame.map(row);
            assert!(far(Vector3::new(x, y, z), there(at)) < near);
        }
    }
}

#[test]
fn a_finer_net_starts_where_the_coarse_one_is() {
    let net = Net::new(sheet(0), Number::ONE).expect("a net");
    let held = held(&net);
    let still = standing(&[], &held);
    let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &still);
    let blown = Wearer {
        wind: v(1.0, 0.0, -4.0),
        ..still
    };
    for _ in 0..30 {
        cloth.step(&net, &Fabric::WOOL, &blown, dt(), FULL_PACE);
    }
    // The same points, each by itself.
    let count = u32::try_from(net.points()).expect("few");
    let own: Vec<_> = (0..count)
        .map(|point| Share {
            points: [point, 0, 0, 0],
            weights: [Number::ONE, Number::ZERO, Number::ZERO, Number::ZERO],
        })
        .collect();
    let (places, speeds) = cloth.finer(&net, &own, &net);
    let mut finer = Cloth::new(&net, net.rest(), Vector3::ZERO, &still);
    finer.set(&net, &places, &speeds, dt());
    for (&now, &was) in finer.places().iter().zip(cloth.places()) {
        assert!(far(now, was) < n(1e-5));
    }
}

#[test]
fn the_same_wearer_ends_on_the_same_bits() {
    let run = || {
        let net = Net::new(sheet(1), Number::ONE).expect("a net");
        let held = held(&net);
        let limbs = [swung(Number::ZERO)];
        let mut cloth = Cloth::new(&net, net.rest(), Vector3::ZERO, &standing(&limbs, &held));
        for tick in 0..60 {
            let limbs = [swung(wave(Number::from_i32(tick) / n(56.0)) * n(0.16))];
            cloth.step(
                &net,
                &Fabric::WOOL,
                &standing(&limbs, &held),
                dt(),
                FULL_PACE,
            );
        }
        digest(&cloth)
    };
    assert_eq!(run(), run());
}

#[test]
fn parts_that_make_no_net_are_refused() {
    let refused = |change: fn(&mut NetParts)| {
        let mut parts = sheet(1);
        change(&mut parts);
        Net::new(parts, Number::ONE).expect_err("no net")
    };
    let points = (ACROSS * DOWN) as usize;
    assert_eq!(refused(|parts| parts.rest.clear()), NetError::Points(0));
    assert_eq!(
        refused(|parts| parts.held.push(900)),
        NetError::UnknownPoint(900)
    );
    assert_eq!(
        refused(|parts| parts.lengths[0].points[1] = 77),
        NetError::UnknownPoint(77)
    );
    assert_eq!(
        refused(|parts| parts.room.truncate(3)),
        NetError::Room {
            wanted: points,
            given: 3
        }
    );
    assert_eq!(
        refused(|parts| parts.lengths[0].rest = Number::ZERO),
        NetError::Number
    );
    assert_eq!(
        refused(|parts| parts.rest[0].x = Number::ONE / Number::ZERO),
        NetError::Number
    );
}

/// Somebody lies on the back on what he wears: it is spread on the floor under him and beside him,
/// and stays there.
#[test]
fn it_lies_on_the_floor_under_a_wearer_who_lies_on_it() {
    let net = Net::new(sheet(1), Number::ONE).expect("a net");
    // From the shoulders to the heels, along the way in which the sheet hangs.
    let trunk = Limb {
        ends: [v(0.0, 0.12, 0.0), v(0.0, 0.12, 0.6)],
        radii: [n(0.13), n(0.12)],
    };
    // It lies as it hung, on him instead of behind him.
    let laid = |at: &Vector3| Vector3::new(at.x, n(0.06), n(1.4) - at.y);
    let places: Vec<_> = net.rest().iter().map(laid).collect();
    let held: Vec<_> = net.held().iter().map(|&at| places[at as usize]).collect();
    let limbs = [trunk];
    let wearer = Wearer {
        floor: Some(Number::ZERO),
        ..standing(&limbs, &held)
    };
    let mut cloth = Cloth::new(&net, &places, Vector3::ZERO, &wearer);
    let mut highest = Number::ZERO;
    for tick in 0..180 {
        cloth.step(&net, &Fabric::WOOL, &wearer, dt(), FULL_PACE);
        if tick > 60 {
            let up = cloth.places().iter().map(|at| at.y);
            highest = up.fold(highest, Number::max);
        }
    }
    assert!(highest < n(0.1), "it stands up to {highest:?}");
    assert!(fastest(&cloth) < n(0.05), "{:?}", fastest(&cloth));
}
