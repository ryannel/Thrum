//! People start another way than they face. They turn round as they go, and one that turns is not
//! backing away: it puts a foot ahead of itself, and does not leap.
use thrum::{FigureLook, FootLook, prelude::*};

use super::{
    Walk, Walker, dot, flat, from, game,
    people::{BRAWLER, MANNEQUIN},
};

/// How far behind the body both feet may be, and how high both ankles, in metres. The tallest
/// person's ankles are 0.11 up as it stands.
const BEHIND: f32 = 0.2;
const HIGH: f32 = 0.3;

/// Both feet of `person` for three quarters of a second as it goes `way` from standing: `before` is
/// how long it runs first and `stood` how long it has had to stop since. They are at most `behind`.
fn starts(person: ModelAsset, [before, stood]: [u16; 2], way: Vec2, behind: f32) -> Result {
    let mut game = game().test()?;
    let hero = game.single::<With<Walker>>()?;
    game.set(hero, Model::new(person))?;
    let mut go = |way: Vec2| -> Result<([f32; 2], FigureLook)> {
        game.steer(Walk::GO, way);
        game.step()?;
        game.screen().picture(true)?;
        let body = flat(game.screen().model_pose(hero).expect("shown").position);
        Ok((body, game.screen().figure(hero).expect("walks")))
    };
    for tick in 0..before + stood {
        go(if tick < before {
            vec2(-1, 0)
        } else {
            Vec2::ZERO
        })?;
    }
    let ahead = [way.x.f32(), -way.y.f32()];
    let ahead = ahead.map(|part| part / way.length().f32());
    for tick in 0..45 {
        let (body, look) = go(way)?;
        let along = |foot: &FootLook| dot(from(body, flat(foot.place)), ahead);
        let front = look.feet.iter().map(along).fold(f32::MIN, f32::max);
        let low = look.feet.iter().map(|foot| foot.place[1]);
        let low = low.fold(f32::MAX, f32::min);
        assert!(
            front > -behind && low < HIGH,
            "{way:?} after {before} and {stood}, tick {tick}: the foremost foot is {front} m ahead \
             and the lower ankle {low} m up: {look:?}"
        );
    }
    Ok(())
}

/// Turned right round and by 135 degrees, at a walk and at the template's own run.
fn turns_round(person: ModelAsset) -> Result {
    let stood = [0, 40];
    // It faces up the stick there.
    for way in [vec2(0, -1), vec2(1, -1), vec2(0, num(-0.28))] {
        starts(person, stood, way.clamp_length(1), BEHIND)?;
    }
    let stopped = [60, 80];
    for way in [vec2(1, 0), vec2(1, -1), vec2(num(0.28), 0)] {
        starts(person, stopped, way.clamp_length(1), BEHIND)?;
    }
    Ok(())
}

#[test]
fn a_person_turns_round_into_a_run_with_its_feet_under_it() -> Result {
    turns_round(super::rules::PERSON)
}

#[test]
fn a_short_person_turns_round_into_a_run_with_its_feet_under_it() -> Result {
    turns_round(BRAWLER)
}

#[test]
fn a_tall_person_turns_round_into_a_run_with_its_feet_under_it() -> Result {
    turns_round(MANNEQUIN)
}

/// It goes on, or back, as its feet are still settling. The one that bears it stays down until the
/// other has come round.
#[test]
fn a_person_who_has_just_stopped_goes_on_without_a_leap() -> Result {
    let people = [(super::rules::PERSON, 50), (BRAWLER, 60), (MANNEQUIN, 75)];
    for (person, before) in people {
        for way in [vec2(-1, 0), vec2(1, 0)] {
            starts(person, [before, 20], way, f32::MAX)?;
        }
    }
    Ok(())
}
