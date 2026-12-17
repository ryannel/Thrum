//! The record says why: every candidate with its target, score and considerations, the winner
//! and the reason, as named data and as lines of text, and it is not world state.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, Cadence, Choice, Commitment, Curve, Entity, Mind, Names, OptionId, Owner, Reason,
    Scoring, SpotRef, ThinkCounter, Why, think,
};

use crate::{
    minds::{Config, run},
    support::n,
};

const OPTIONS: &[&str] = &["graze", "go to drink", "rest"];
const EVENTS: &[&str] = &["spot closed"];

fn ratio(a: i32, b: i32) -> N {
    n(a) / n(b)
}

fn water(index: u16) -> About {
    About::Spot(SpotRef {
        owner: Owner::Piece(0),
        index,
    })
}

fn label(about: &About) -> String {
    match about {
        About::Spot(spot) => format!("at spot {}", spot.index),
        About::Entity(e) => format!("to #{}", e.0),
        About::Point { order, .. } => format!("to point {order}"),
        About::Percept { id, .. } => format!("percept {}", id.0),
        About::Nothing => String::new(),
    }
}

/// A deer whose thirst and hunger are given, scoring graze, go to drink at two spots, and rest.
fn score_deer(
    choice: &mut Choice,
    tick: u64,
    thirst: i32,
    hunger: i32,
    commitment: Commitment,
) -> Why {
    let mind = Mind {
        cadence: Cadence::every(1).expect("a cadence"),
        commitment,
        events: EVENTS,
    };
    let mut why = Why::default();
    think(
        Entity(7),
        choice,
        tick,
        &mind,
        &mut Scoring::default(),
        |_, scoring| {
            let _ = scoring
                .score(OptionId(0))
                .by("hunger", ratio(hunger, 100), Curve::plain());
            for (spot, distance) in [(0, 12), (1, 30)] {
                let _ = scoring
                    .score(OptionId(1))
                    .about(water(spot))
                    .by("thirst", ratio(thirst, 100), Curve::plain())
                    .by("distance", n(distance), Curve::falling(n(0), n(60)));
            }
            let _ = scoring
                .score(OptionId(2))
                .by("tired", ratio(1, 10), Curve::plain());
        },
        Some(&mut why),
    );
    why
}

fn commitment() -> Commitment {
    Commitment {
        bonus: ratio(15, 100),
        stay: 20,
    }
}

#[test]
fn the_record_holds_every_candidate_consideration_winner_and_reason() {
    let mut choice = ThinkCounter::default().join(0);
    let why = score_deer(&mut choice, 3, 90, 20, commitment());
    assert_eq!((why.character, why.tick, why.elapsed), (Entity(7), 3, 3));
    let shape: Vec<(OptionId, About, usize)> = why
        .candidates
        .iter()
        .map(|c| (c.option, c.about, c.considerations.len()))
        .collect();
    assert_eq!(
        shape,
        vec![
            (OptionId(0), About::Nothing, 1),
            (OptionId(1), water(0), 2),
            (OptionId(1), water(1), 2),
            (OptionId(2), About::Nothing, 1),
        ]
    );
    let near = &why.candidates[1];
    let distance = near.considerations[1];
    assert_eq!((distance.name, distance.read), ("distance", n(12)));
    assert_eq!(distance.value, Curve::falling(n(0), n(60)).value(n(12)));
    assert_eq!(
        near.score,
        near.considerations[0].counted * distance.counted
    );
    assert_eq!((why.winner, why.highest), (Some(1), Some(1)));
    assert_eq!(why.reason, Some(Reason::Highest));
    assert_eq!(why.before, None);
    // Hunger rises: graze scores higher, but the stay holds the drink.
    let why = score_deer(&mut choice, 6, 40, 70, commitment());
    assert_eq!((why.winner, why.highest), (Some(1), Some(0)));
    assert_eq!(why.reason, Some(Reason::Stay));
    assert_eq!(why.stood, Some((3, 20)));
    assert_eq!(why.before, Some((OptionId(1), water(0))));
    // After the stay, by less than the bonus.
    let why = score_deer(&mut choice, 30, 60, 70, commitment());
    assert_eq!(why.reason, Some(Reason::Bonus));
    assert!(why.kept_by_bonus);
    // An event names itself.
    choice.think_now(0);
    let why = score_deer(&mut choice, 31, 10, 90, commitment());
    assert_eq!(why.reason, Some(Reason::Event("spot closed")));
    assert_eq!(choice.option, Some(OptionId(0)));
    // Done.
    choice.done();
    let why = score_deer(&mut choice, 32, 95, 10, commitment());
    assert_eq!(why.reason, Some(Reason::Done));
    // Held.
    choice.hold(OptionId(2), About::Nothing, 33);
    let why = score_deer(&mut choice, 34, 95, 10, commitment());
    assert_eq!(why.reason, Some(Reason::Held));
    assert_eq!(why.candidates.len(), 0);
}

#[test]
fn the_record_reads_as_one_line_a_candidate() {
    let names = Names {
        options: OPTIONS,
        about: &label,
    };
    let mut choice = ThinkCounter::default().join(0);
    score_deer(&mut choice, 3, 90, 20, commitment());
    let why = score_deer(&mut choice, 6, 40, 70, commitment());
    let lines = why.lines(&names);
    for line in &lines {
        println!("{line}");
    }
    assert_eq!(lines.len(), 5, "a heading and one line for each candidate");
    assert_eq!(
        lines[0],
        "#7 tick 6 (3 ticks since its last scoring): keeps go to drink at spot 0 - held by the \
         minimum stay (3 of 20 ticks) over graze"
    );
    assert!(lines[1].starts_with("  graze"), "{}", lines[1]);
    assert!(
        lines[1].contains("0.700 = hunger 0.70 -> 0.700"),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].starts_with("> go to drink at spot 0"),
        "{}",
        lines[2]
    );
    assert!(
        lines[2]
            .contains("= thirst 0.40 -> 0.400 counts 0.520 x distance 12 -> 0.800 counts 0.880"),
        "{}",
        lines[2]
    );
    assert!(lines[3].starts_with("  go to drink at spot 1"));
    let why = score_deer(&mut choice, 30, 60, 70, commitment());
    assert!(
        why.lines(&names)[0]
            .ends_with("keeps go to drink at spot 0 - kept by the bonus of 0.150 over graze"),
        "{}",
        why.lines(&names)[0]
    );
    choice.think_now(0);
    let why = score_deer(&mut choice, 31, 10, 90, commitment());
    assert!(
        why.lines(&names)[0].ends_with(
            "leaves go to drink at spot 0 for graze - event \"spot closed\", then highest score"
        ),
        "{}",
        why.lines(&names)[0]
    );
    choice.hold(OptionId(2), About::Nothing, 33);
    let why = score_deer(&mut choice, 34, 95, 10, commitment());
    assert!(why.lines(&names)[0].ends_with("rest - held by the game, nothing scored"));
}

#[test]
fn reading_the_record_changes_no_digest() {
    let config = Config {
        marks: vec![(4, 2), (9, 5)],
        stay: 6,
        ..Config::new(24, 4, 40)
    };
    let without = run(&config);
    let with = run(&Config {
        record: true,
        ..config
    });
    let mut records = 0;
    for (tick, (a, b)) in without.iter().zip(&with).enumerate() {
        assert_eq!(a.digest, b.digest, "tick {}", tick + 1);
        assert_eq!(a.scored, b.scored);
        assert_eq!(a.whys.len(), 0);
        assert_eq!(b.whys.len(), b.scored.len());
        records += b.whys.len();
    }
    assert!(records > 200);
}
