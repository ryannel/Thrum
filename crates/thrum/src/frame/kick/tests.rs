use super::*;
use crate::seconds;

fn running(kick: Kick) -> Running {
    let mut kicks = Kicks::default();
    kicks.kick(&kick);
    kicks.running[0].expect("a kick")
}

/// The share of its peak a kick shows, over twice its time.
fn way(kick: Kick) -> Vec<f32> {
    let kick = running(kick);
    let step = kick.lasting / 1000.0;
    (0..2000_u16)
        .map(|at| kick.share(f32::from(at) * step))
        .collect()
}

#[test]
fn a_kick_reaches_its_peak_swings_past_by_its_bounce_and_settles_in_its_time() {
    for bounce in [0.0, 0.05, 0.1, 0.3, 0.6] {
        for time in [0.08, 0.25, 1.5] {
            let way = way(Kick::up(1.0).bounce(bounce).lasting(seconds(time)));
            let (high, low) = way.iter().fold((0.0_f32, 0.0_f32), |(high, low), at| {
                (high.max(*at), low.min(*at))
            });
            assert!((high - 1.0).abs() < 1e-3, "{bounce} {time}: peak {high}");
            assert!((low + bounce).abs() < 1e-3, "{bounce} {time}: past {low}");
            let left = way[1000..]
                .iter()
                .fold(0.0_f32, |most, at| most.max(at.abs()));
            assert!(left <= 0.04, "{bounce} {time}: {left} is left");
        }
    }
}

#[test]
fn kicks_add_up_and_the_oldest_gives_way() {
    let mut kicks = Kicks::default();
    kicks.kick(&Kick::up(1.0));
    kicks.kick(&Kick::up(2.0).back(0.5));
    kicks.settle(10.0);
    let one = running(Kick::up(1.0)).share(0.05);
    let both = kicks.settle(10.05).expect("a kick");
    assert!((both.0[0] - 3.0 * one).abs() < 1e-3, "{both:?}");
    assert!((both.shift().z - 0.5 * one).abs() < 1e-3, "{both:?}");
    assert_eq!(kicks.settle(10.6), None, "they are over");

    for _ in 0..20 {
        kicks.kick(&Kick::up(1.0));
    }
    kicks.settle(20.0);
    let most = kicks.settle(20.05).expect("a kick");
    assert!((most.0[0] - 16.0 * one).abs() < 1e-2, "{most:?}");
}

#[test]
fn a_range_is_drawn_again_for_each_kick_and_stays_in_it() {
    let kick = Kick::up(1.0).side_between(-0.4, 0.4);
    let sides: Vec<f32> = (0..64).map(|count| kick.drawn(count).0[1]).collect();
    assert!(sides.iter().all(|side| side.abs() <= 0.4));
    assert!(sides.iter().any(|side| *side > 0.2) && sides.iter().any(|side| *side < -0.2));
    assert_eq!(kick.drawn(3), kick.drawn(3));
    assert!((kick.drawn(9).0[0] - 1.0).abs() < 1e-6);
}

#[test]
fn a_nudge_lasts_one_picture_at_its_peak() {
    let mut kicks = Kicks::default();
    kicks.nudge(&Kick::lift(0.01).roll(0.5));
    kicks.nudge(&Kick::lift(0.02));
    let nudged = kicks.settle(0.0).expect("a nudge");
    assert!((nudged.shift().y - 0.03).abs() < 1e-6 && (nudged.0[2] - 0.5).abs() < 1e-6);
    assert_eq!(kicks.settle(0.01), None);
}

#[test]
fn a_spring_goes_the_same_way_at_any_picture_rate_and_is_there_in_time() {
    for bounce in [0.0, 0.2] {
        let run = |rate: u16| {
            let mut spring = Spring {
                bounce,
                ..Spring::at(1.0)
            };
            let mut ends = Vec::new();
            for tenth in 0..8 {
                let target = if tenth < 4 { 5.0 } else { -2.0 };
                for _ in 0..rate / 10 {
                    spring.step(target, 0.3, 1.0 / f32::from(rate));
                }
                ends.push(spring.value());
            }
            ends
        };
        let (slow, fast) = (run(30), run(120));
        for (a, b) in slow.iter().zip(&fast) {
            assert!((a - b).abs() < 1e-4, "{slow:?} and {fast:?}");
        }
        assert!((slow[2] - 5.0).abs() < 0.04 * 4.0, "{slow:?}");
    }
    let mut spring = Spring {
        bounce: 0.2,
        ..Spring::at(0.0)
    };
    let mut most = 0.0_f32;
    for _ in 0..400 {
        spring.step(1.0, 0.3, 0.001);
        most = most.max(spring.value());
    }
    assert!((most - 1.2).abs() < 1e-3, "{most}");
    spring.step(7.0, 0.0, 0.01);
    assert_eq!(spring.value().to_bits(), 7.0_f32.to_bits());
}
