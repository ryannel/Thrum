//! Two people with the traits of common free packs walk the course that the template's person walks.
use thrum::{TestGame, prelude::*};

use super::{Seen, Walk, Walker, game, walk};

/// Like KayKit's: no clip of its own, and two files of motion on its skeleton.
pub(super) const BRAWLER: ModelAsset =
    ModelAsset::new("Brawler", [-0.8, 0.0, -0.4], [0.8, 1.4, 0.4]);
/// Like Quaternius's: every clip in its own file, and feet that tremble and creep.
pub(super) const MANNEQUIN: ModelAsset =
    ModelAsset::new("mannequin", [-0.8, 0.0, -0.4], [0.8, 1.9, 0.4]);

/// The whole course: open ground with hard turns and circles, a stop, a slope, steps and a jump.
fn course(person: ModelAsset, [slowly, quickly]: [&str; 2]) -> Result {
    let started = || -> Result<TestGame> {
        let mut game = game().test()?;
        let hero = game.single::<With<Walker>>()?;
        game.set(hero, Model::new(person))?;
        walk(&mut game, 10, |_| Vec2::ZERO)?;
        Ok(game)
    };
    let went = |seen: &Seen, clip: &str| {
        assert!(seen.clips.contains(clip), "{:?}", seen.clips);
        assert!(seen.steps > 4, "{} steps", seen.steps);
    };
    let mut open = started()?;
    let ways = [
        vec2(-1, 0),
        vec2(0, -1),
        vec2(1, 1),
        vec2(-1, 0),
        vec2(0, 0),
    ];
    let (seen, last) = walk(&mut open, 270, |tick| ways[usize::from(tick / 45).min(4)])?;
    went(&seen, quickly);
    assert_eq!(last.planted().count(), 2, "it stands: {last:?}");
    let round = |tick: u16| {
        let turned = f32::from(tick) / 60.0 * std::f32::consts::TAU / 3.0;
        vec2(num(0.25 * turned.sin()), num(0.25 * turned.cos()))
    };
    let (seen, _) = walk(&mut open, 180, round)?;
    went(&seen, slowly);
    let mut slope = started()?;
    let (seen, _) = walk(&mut slope, 200, |_| vec2(0, num(0.25)))?;
    went(&seen, slowly);
    let mut steps = started()?;
    walk(&mut steps, 80, |_| vec2(1, 0))?;
    let (seen, _) = walk(&mut steps, 200, |_| vec2(num(0.25), 0))?;
    went(&seen, slowly);
    let mut jump = started()?;
    walk(&mut jump, 40, |_| vec2(-1, 0))?;
    jump.press(Walk::JUMP);
    let (seen, last) = walk(&mut jump, 90, |_| vec2(-1, 0))?;
    assert!(seen.jumped && !last.in_air);
    Ok(())
}

#[test]
fn a_person_with_borrowed_motion_walks_the_course() -> Result {
    course(BRAWLER, ["Walking_A", "Running_A"])
}

#[test]
fn a_person_with_captured_clips_walks_the_course() -> Result {
    course(MANNEQUIN, ["Walk_Loop", "Jog_Fwd_Loop"])
}

/// A person who looks one way and goes another steps backwards and to the side, by clips of its own
/// or by its walk played back.
#[test]
fn a_person_who_aims_backs_away_and_sidesteps() -> Result {
    for (person, back) in [
        (super::rules::PERSON, "Walk"),
        (BRAWLER, "Walking_Backwards"),
    ] {
        let mut game = game().test()?;
        let hero = game.single::<With<Walker>>()?;
        game.set(hero, Model::new(person))?;
        game.hold(Walk::AIM);
        let looks = game.get::<Transform3d>(hero)?.rotation;
        for (way, clip) in [(vec2(0, -1), back), (vec2(1, 0), ""), (vec2(1, -1), "")] {
            let (seen, last) = walk(&mut game, 100, |_| way * num(0.2))?;
            assert!(
                clip.is_empty() || seen.clips.contains(clip),
                "{:?}",
                seen.clips
            );
            assert!(seen.steps > 2, "{way:?}: {} steps", seen.steps);
            let [x, _, z] = last.facing;
            assert!(
                x.abs() < 0.05 && z < -0.99,
                "it looks where the rules say: {last:?}"
            );
            assert_eq!(game.get::<Transform3d>(hero)?.rotation, looks);
        }
    }
    Ok(())
}

/// Wherever in its stride a run stops, both feet come to stand, and then it turns right round and
/// walks back the way it came.
#[test]
fn a_person_who_stops_and_turns_right_round_walks_on() -> Result {
    for person in [super::rules::PERSON, BRAWLER, MANNEQUIN] {
        for running in [68, 72, 76] {
            let mut game = game().test()?;
            let hero = game.single::<With<Walker>>()?;
            game.set(hero, Model::new(person))?;
            walk(&mut game, running, |_| vec2(1, 0))?;
            let (_, last) = walk(&mut game, 210, |_| Vec2::ZERO)?;
            assert_eq!(last.planted().count(), 2, "after {running}: {last:?}");
            let (seen, last) = walk(&mut game, 70, |_| vec2(num(-0.26), 0))?;
            assert!(seen.steps > 1, "after {running}: {} steps", seen.steps);
            assert!(last.facing[0] < -0.9, "after {running}: {last:?}");
        }
    }
    Ok(())
}
