//! Getting up: the person of the third-person template from its back and from its front.
use glam::{Quat, Vec3};
use thrum_animation::{Pose, rise};
use thrum_asset::animation::LimbKind;

use crate::cloak::PERSON;

/// The tick at which it stands.
const LAST: u8 = 144;

fn poses(back: bool) -> Vec<Pose> {
    let steps = (0..=LAST).map(|step| {
        let mut pose = Pose::default();
        rise::pose(&PERSON.gaits, back, f32::from(step) / 60.0, None, &mut pose);
        pose
    });
    steps.collect()
}

#[test]
fn one_gets_up_from_the_ground_to_how_it_stands_without_a_jump() {
    let limbs = PERSON.gaits.set().limbs();
    let joint = |kind: LimbKind| {
        let mut own = limbs.iter().filter(|limb| limb.kind == kind as u32);
        own.next().expect("a person has one").joint as usize
    };
    let (hips, head) = (joint(LimbKind::Hips), joint(LimbKind::Head));
    let ahead = PERSON.gaits.forward();
    for back in [true, false] {
        let poses = poses(back);
        let [lies, stands] = [&poses[0], &poses[usize::from(LAST)]];
        assert!(lies.model_position(hips).y < 0.2 && lies.model_position(head).y < 0.45);
        // From the back the head is behind the hips, and from the front it is ahead.
        let way = (lies.model_position(head) - lies.model_position(hips)).dot(ahead);
        assert!(if back { way < -0.3 } else { way > 0.3 }, "{way}");
        assert!(stands.model_position(hips).y > 0.8 && stands.model_position(head).y > 1.3);
        for (at, pair) in poses.windows(2).enumerate() {
            for joint in 0..pair[0].model.len() {
                let [from, to] = [&pair[0], &pair[1]].map(|pose| pose.model_position(joint));
                assert!(from.distance(to) * 60.0 < 4.5, "joint {joint} at {at}");
                assert!(to.y > -0.06, "joint {joint} at {at}: {to}");
            }
        }
    }
}

#[test]
fn a_foot_that_is_under_it_stays_there_as_it_stands_up() {
    let legs = PERSON.gaits.set().legs().iter();
    let poses = poses(true);
    let still = legs.map(|leg| leg.foot() as usize).any(|foot| {
        let first = poses[88].model_position(foot);
        let on = &poses[88..106];
        on.iter()
            .all(|pose| pose.model_position(foot).distance(first) < 0.01)
    });
    assert!(still);
}

/// One that lies half on its side and the other way round comes round over the ground: its hands and
/// its feet stay down, and it never hangs in the air.
#[test]
fn one_that_lies_another_way_gathers_itself_along_the_ground() {
    let gaits = &PERSON.gaits;
    let hips = gaits.set().limbs()[0].joint as usize;
    let feet = gaits.set().legs().iter().map(|leg| leg.foot() as usize);
    let hands = gaits.set().arms().iter().map(|arm| arm.joints[2] as usize);
    let ends: Vec<usize> = feet.chain(hands).collect();
    for back in [true, false] {
        let mut lay = Pose::default();
        rise::pose(gaits, back, 0.0, None, &mut lay);
        let along = lay.model_rotation(hips) * Vec3::Y;
        let turned = Quat::from_rotation_y(2.0) * Quat::from_axis_angle(along.normalize(), 0.9);
        lay.rotations[hips] = turned * lay.rotations[hips];
        lay.globals(gaits.parents());
        let at = |step: u8| {
            let mut pose = Pose::default();
            rise::pose(gaits, back, f32::from(step) / 60.0, Some(&lay), &mut pose);
            pose
        };
        let (first, last) = (at(0), at(36));
        for joint in 0..lay.model.len() {
            let moved = first.model_position(joint);
            let moved = moved.distance(lay.model_position(joint));
            assert!(moved < 0.02, "joint {joint} jumps by {moved}");
        }
        let mut before = first.clone();
        for step in 1..=36 {
            let pose = at(step);
            for &joint in &ends {
                let over = |pose: &Pose| pose.model_position(joint).y;
                let most = over(&first).max(over(&last)) + 0.03;
                assert!(
                    over(&pose) < most,
                    "joint {joint} at {step}: {}",
                    over(&pose)
                );
                let went = before
                    .model_position(joint)
                    .distance(pose.model_position(joint));
                assert!(
                    went * 60.0 < 6.0,
                    "joint {joint} at {step}: {}",
                    went * 60.0
                );
            }
            before = pose;
        }
    }
}
