//! The start of the retained timelines of the house and the square, stepped with rewinds, and how a
//! few seconds of the square look.

use thrum::prelude::*;
use walkers3d_sdk::{
    judge::{Judge, Judgement},
    rehearsal::{self, Run, Trace},
};

/// Run a scene and hold it against what was retained of it: every tick of the house, and the
/// checkpoints of the square.
fn as_retained(people: u32, ticks: u32) -> Trace {
    let trace = rehearsal::trace(people, ticks, false).expect("a run");
    let mut held = 0;
    for row in include_str!("../retained/walkers.txt").lines() {
        let words: Vec<_> = row.split_whitespace().collect();
        let ["slice" | "checkpoint", who, tick, digest] = words[..] else {
            continue;
        };
        let tick: u32 = tick.parse().expect("a tick");
        if who.parse() != Ok(people) || tick > ticks {
            continue;
        }
        let digest = u64::from_str_radix(digest, 16).expect("a retained digest");
        assert_eq!(trace.timeline[tick as usize - 1], digest, "tick {tick}");
        held += 1;
    }
    assert!(held >= 2, "nothing is retained of it");
    trace
}

#[test]
fn the_house_is_visited_as_it_was_retained_whatever_is_rewound() {
    let trace = as_retained(1, 240);
    let seen = trace.witnesses;
    assert_eq!((trace.rewinds, seen.in_walls), (2, 0), "{seen:?}");
    assert!(seen.replays > 0 && seen.raised > 0, "{seen:?}");
}

#[test]
fn the_square_goes_as_it_was_retained_whatever_is_rewound() {
    let trace = as_retained(200, 120);
    assert!(trace.changed_rewinds > 0 && trace.witnesses.replays > 0);
}

#[test]
fn sixty_people_keep_apart_and_go_the_way_they_look() -> Result {
    let mut run = Run::new(60)?;
    let mut judge = Judge::default();
    for _ in 0..600 {
        run.step(false)?;
        judge.look(&mut run)?;
    }
    let worst = judge.worst;
    assert!(worst.nearest > num(0.4) && worst.in_walls == 0, "{worst:?}");
    assert!(worst.steps > 5_000 && worst.held < 300, "{worst:?}");
    assert!(
        worst.reversed == 0 && worst.sideways * 100 < worst.steps,
        "{worst:?}"
    );
    assert_eq!(worst.shivers, 0, "{worst:?}");
    Ok(())
}

/// Six guards walk through fourteen doors, and none is held up for longer than a door takes.
#[test]
fn the_guards_of_the_manor_go_through_its_doors() -> Result {
    let worst = guards_walk(1_800)?;
    assert!(worst.held < DOOR_TAKES && worst.in_walls == 0, "{worst:?}");
    Ok(())
}

#[test]
#[ignore = "long: guards whose rounds meet at a door in one of many ways, minutes in"]
fn the_guards_of_the_manor_walk_for_ten_minutes() -> Result {
    let worst = guards_walk(36_000)?;
    assert!(worst.held < DOOR_TAKES && worst.in_walls == 0, "{worst:?}");
    Ok(())
}

/// The ticks in which somebody stops at a door, opens it, lets by who comes the other way and is through.
const DOOR_TAKES: u32 = 300;

fn guards_walk(ticks: u32) -> Result<Judgement> {
    let mut run = Run::new(rehearsal::GUARDS)?;
    let mut judge = Judge::default();
    for _ in 0..ticks {
        run.step(false)?;
        judge.look(&mut run)?;
    }
    Ok(judge.worst)
}

/// Somebody with a body of his own is a wall to what is thrown at him.
#[test]
fn a_thrown_crate_bounces_off_the_crowd() -> Result {
    let mut run = Run::new(200)?;
    run.step(false)?;
    let thrown = rehearsal::throw_a_crate(&mut run.game, vec3(0, 1.2, 22), vec3(0, 2, -11))?;
    let mut back = Num::ZERO;
    for _ in 0..120 {
        run.step(false)?;
        let body: Body3d = run.game.get(thrown)?;
        back = back.max(body.velocity().z);
    }
    assert!(back > 0.3, "it flew on through them: {back:?}");
    assert_eq!(run.in_walls()?, 0);
    Ok(())
}
