//! A two-legged body leaves the ground and lands.
use crate::native_rig::cook_rig;
use glam::{Mat4, Vec3};
use std::sync::Arc;
use thrum_animation::{Body, Ground, GroundHit, Locomotion, Pose, Published, Support};

const DT: f32 = 1.0 / 60.0;

struct Flat;

impl Ground for Flat {
    fn probe(&self, _: f32, _: f32, top: f32) -> Option<GroundHit> {
        (top >= 0.0).then_some(GroundHit {
            height: 0.0,
            normal: Vec3::Y,
        })
    }
}

/// The body at `tick`: it goes at `speed`, and is in the air for 0.7 s from half a second in.
fn hop(tick: u16, speed: f32) -> Published {
    let time = f32::from(tick) * DT;
    let flight = time - 0.5;
    let height = flight * (0.35 - flight / 2.0) * 22.0;
    let aloft = (0.0..0.7).contains(&flight) && height > 1e-4;
    let place = Vec3::new(speed * time, if aloft { height } else { 0.0 }, 0.0);
    let support = if aloft { Support::Air } else { Support::Ground };
    Published::new(place, 0.0).supported(support)
}

/// How high each ankle is over the entity's own place, and where its hips are, at one moment.
fn shown(body: &Body, rig: &Locomotion, alpha: f32) -> ([Vec3; 2], f32) {
    let mut pose = Pose::default();
    body.pose(rig, alpha, &mut pose);
    let world = body.presented(alpha).world(Mat4::IDENTITY);
    let legs = rig.set().legs();
    let feet = [0, 1].map(|i| {
        let foot = pose.model_position(legs[i].foot() as usize);
        world.transform_point3(foot) - body.presented(alpha).position
    });
    (feet, pose.model_position(legs[0].chain()[0] as usize).y)
}

#[test]
fn a_body_draws_its_legs_up_in_the_air_and_gives_as_it_lands() {
    let (_, rig) = cook_rig("walker");
    for speed in [0.0, 1.0] {
        let start = hop(0, speed);
        let ground: Arc<dyn Ground> = Arc::new(Flat);
        let mut body = Body::on(&rig, 7, Mat4::IDENTITY, DT, 0, start, Some(ground));
        let still = shown(&body, &rig, 1.0);
        let mut before = still.0;
        let (mut highest, mut lowest_hips) = (0.0_f32, f32::INFINITY);
        for tick in 1..=120 {
            body.advance(&rig, hop(tick, speed));
            for alpha in [0.25, 0.5, 0.75, 1.0] {
                let (feet, hips) = shown(&body, &rig, alpha);
                for (now, then) in feet.iter().zip(&before) {
                    let jumped = (*now - *then).length();
                    assert!(jumped < 0.05, "{speed}: tick {tick}+{alpha}: {jumped} m");
                }
                before = feet;
                if tick == 50 {
                    // At the top of the hop.
                    highest = feet[0].y.min(feet[1].y);
                }
                if tick > 72 {
                    lowest_hips = lowest_hips.min(hips);
                }
            }
        }
        let leg = rig.leg_reach();
        assert!(highest > still.0[0].y + 0.15 * leg, "{speed}: {highest}");
        assert!(lowest_hips < still.1 - 0.05 * leg, "{speed}: {lowest_hips}");
        let (feet, hips) = shown(&body, &rig, 1.0);
        assert!((hips - still.1).abs() < 0.03 * leg, "{speed}: {hips}");
        assert!(feet.iter().any(|foot| foot.y < still.0[0].y + 0.02 * leg));
    }
}
