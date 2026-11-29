use super::{
    move_steps::{snap_move, stair_move},
    move_support::*,
};
use thrum_core::profile::StateEncode;
use thrum_sim3d::{MoveLeg, SweepGap, sweep};

fn on_path(moved: &MoveResult, time: Number) -> Vector3 {
    let leg = moved
        .legs()
        .iter()
        .find(|leg| time >= leg.start_time && time <= leg.end_time)
        .expect("valid fixture");
    interpolate(leg, time)
}

fn interpolate(leg: &MoveLeg, time: Number) -> Vector3 {
    leg.start + (leg.end - leg.start) * ((time - leg.start_time) / (leg.end_time - leg.start_time))
}

fn continuous(moved: &MoveResult, start: Vector3) {
    let mut cursor = start;
    let mut time = Number::ZERO;
    for (index, leg) in moved.legs().iter().enumerate() {
        assert_eq!((leg.start, leg.start_time), (cursor, time));
        assert!(leg.end_time > leg.start_time);
        if leg.start == leg.end {
            assert_eq!(index + 1, moved.legs().len(), "only a final rest");
        }
        (cursor, time) = (leg.end, leg.end_time);
    }
    assert_eq!((cursor, time), (moved.end, ONE));
    for contact in moved.contacts() {
        near(
            on_path(moved, contact.fraction),
            contact.mover_position,
            ratio(1, 64),
        );
    }
}

#[test]
fn free_slide_and_stop_spend_the_actual_cast_fraction() {
    let mover = sphere(ZERO, ONE);
    let empty = FixedLevel::default();
    for motion in [ZERO, v(0, 1, 3)] {
        let moved = run(mover, motion, &empty, MoveSettings::default());
        continuous(&moved, ZERO);
        assert_eq!(moved.end, motion);
        assert_eq!(moved.legs().len(), 1);
    }
    for (wall, motion, approx, name) in [
        (
            block(v(3, 0, 0), v(1, 8, 8)),
            v(3, 0, 3),
            ratio(1, 3),
            "diagonal slide",
        ),
        (
            block(v(4, 0, 0), v(1, 8, 8)),
            v(8, 0, 0),
            ratio(1, 4),
            "head-on stop",
        ),
    ] {
        let level = FixedLevel::assemble(&[piece(0, wall)]);
        let moved = run(mover, motion, &level, MoveSettings::default());
        println!(
            "{}: {} contacts, {} legs",
            name,
            moved.contacts().len(),
            moved.legs().len()
        );
        continuous(&moved, ZERO);
        assert_eq!(moved.legs().len(), 2);
        let cast = sweep(mover, motion, wall, SweepGap::HalfTolerance)
            .expect("valid fixture")
            .expect("valid fixture");
        let [first, second] = moved.legs() else {
            unreachable!()
        };
        assert_eq!(first.end_time, cast.fraction);
        close(first.end_time, approx, ratio(1, 128));
        if motion.z == Number::ZERO {
            assert_eq!(second.end, second.start);
        } else {
            assert_eq!(second.end.z, motion.z);
            close(second.end.x, second.start.x, ratio(1, 128));
        }
    }
}

fn proportional(legs: &[MoveLeg], span: Number) {
    let length = |leg: &MoveLeg| (leg.end - leg.start).length();
    let total = legs.iter().fold(Number::ZERO, |sum, leg| sum + length(leg));
    for leg in legs {
        close(
            leg.end_time - leg.start_time,
            span * (length(leg) / total),
            ratio(1, 1 << 20),
        );
    }
}

#[test]
fn step_and_snap_share_time_by_length_and_the_rise_has_speed() {
    let climbed = stair_move(ratio(29, 64), half(), false);
    let [approach, rise, crossing, descent] = climbed.legs() else {
        panic!("complete stair path")
    };
    continuous(&climbed, approach.start);
    let impact = climbed.contacts().next().expect("valid fixture");
    assert_eq!(impact.fraction, rise.start_time);
    proportional(&[*rise, *crossing, *descent], ONE - impact.fraction);
    let middle_time = (rise.start_time + rise.end_time) / n(2);
    near(
        on_path(&climbed, middle_time),
        (rise.start + rise.end) / n(2),
        ratio(1, 1 << 20),
    );
    let speed = (rise.end - rise.start).length() / (rise.end_time - rise.start_time);
    let total = [rise, crossing, descent]
        .iter()
        .fold(Number::ZERO, |sum, leg| {
            sum + (leg.end - leg.start).length()
        });
    assert!(speed.is_finite() && speed > Number::ZERO);
    close(speed, total / (ONE - impact.fraction), ratio(1, 1 << 19));
    let snapped = snap_move(ratio(29, 64), half(), false, false);
    continuous(&snapped, snapped.legs()[0].start);
    proportional(snapped.legs(), ONE);
}
