//! Bodies stepped among a level that stays give what they give with the level's bodies beside them
//! in the list: the same bodies, contacts and events, to the bit.
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateEncode, Vector, random},
};
use thrum_sim2d::bodies::{
    Body, BodyEntry, BodyKind, BodyShape, BodyStep, Contacts, FixedBodies, Rotation, Settings,
};

const LEVEL: u128 = 1 << 100;

fn at(x: N, y: N) -> Vector {
    Vector { x, y }
}

/// A floor of three hundred pieces, a third of them tilted, without the pieces in a gap.
fn level(gap: std::ops::Range<i32>) -> Vec<BodyEntry> {
    let pieces = (0..300).filter(|index| !gap.contains(index));
    pieces
        .map(|index| {
            let half = at(N::ONE, N::ONE);
            let shape = if index % 5 == 0 {
                BodyShape::Circle { radius: N::ONE }
            } else {
                BodyShape::Box { half }
            };
            let mut body = Body::try_new(BodyKind::Static, shape, N::ONE)
                .expect("a fixed piece")
                .at(at(
                    N::from_i32(index * 2 - 300),
                    N::from_i32(index % 7) / N::from_i32(4),
                ));
            if index % 3 == 0 {
                let along = at(N::from_i32(4), N::ONE);
                body = body.turned(Rotation::from_direction(along).expect("a direction"));
            }
            let id = StableId(LEVEL + u128::try_from(index).expect("a piece"));
            BodyEntry::new(id, body)
        })
        .collect()
}

/// Balls, boxes and capsules that spin, one that is carried and one that is shot along the floor.
fn falling() -> Vec<BodyEntry> {
    (0..60_u32)
        .map(|index| {
            let along = random(3, 0, u128::from(index), 0) * N::from_i32(80) - N::from_i32(40);
            let height = N::from_i32(4) + random(3, 0, u128::from(index), 1) * N::from_i32(20);
            let kind = if index == 7 {
                BodyKind::Kinematic
            } else {
                BodyKind::Dynamic
            };
            let radius = N::from_i32(1) / N::from_i32(2);
            let shape = match index % 3 {
                0 => BodyShape::Box {
                    half: at(radius, radius / N::from_i32(2)),
                },
                1 => BodyShape::Circle { radius },
                _ => BodyShape::Capsule {
                    half_length: radius,
                    radius: radius / N::from_i32(2),
                },
            };
            let mut body = Body::try_new(kind, shape, N::ONE)
                .expect("a body")
                .at(at(along, height));
            match index {
                7 => body.linear = at(N::ONE, N::ZERO),
                11 => body.linear = at(N::from_i32(200), N::from_i32(-40)),
                _ => body.angular = random(3, 0, u128::from(index), 2) * N::from_i32(12),
            }
            BodyEntry::new(StableId(u128::from(index) + 1), body)
        })
        .collect()
}

fn digest(contacts: &Contacts) -> u64 {
    let mut digest = Digest::default();
    contacts.encode(&mut digest);
    digest.finish()
}

#[test]
fn a_level_that_stays_changes_no_result() {
    let settings = Settings::new(N::ONE / N::from_i32(60));
    let (mut beside, mut among) = (falling(), falling());
    let mut contacts = [Contacts::editable(), Contacts::editable()];
    let mut steps = [BodyStep::new(), BodyStep::new()];
    let mut asleep = 0;
    // The level loses pieces under bodies at rest, and has them again.
    for (gap, ticks) in [(0..0, 260), (120..180, 60), (0..0, 60)] {
        let mut fixed = FixedBodies::new(level(gap.clone()));
        for tick in 0..ticks {
            let own = beside.len();
            beside.extend(level(gap.clone()));
            let mut events = [Vec::new(), Vec::new()];
            steps[0]
                .step(&settings, &mut beside, &mut contacts[0], &mut events[0])
                .expect("a step");
            beside.truncate(own);
            steps[1]
                .step_among(
                    &settings,
                    &mut among,
                    &mut fixed,
                    &mut contacts[1],
                    &mut events[1],
                )
                .expect("a step among the level");
            for (a, b) in beside.iter().zip(&among) {
                assert_eq!((a.id, a.body), (b.id, b.body), "tick {tick}");
            }
            assert_eq!(among.len(), own);
            assert_eq!(events[0], events[1], "tick {tick}");
            assert_eq!(contacts[0], contacts[1], "tick {tick}");
            assert_eq!(digest(&contacts[0]), digest(&contacts[1]));
            assert_eq!(steps[0].stats(), steps[1].stats());
        }
        asleep = asleep.max(steps[1].stats().asleep);
        // A step pays for the pieces near a moving body.
        assert!(fixed.given() < 100, "{} pieces", fixed.given());
    }
    assert!(asleep > 5, "{asleep} bodies slept");
}
