//! The think cadence spreads the work and tells the game how long it has been: think numbers
//! from a counter, turns that a spawn or despawn never moves, marks that score out of turn, and
//! the same characters in the same ticks on one worker, on many and after a rewind.

use thrum_npc::{
    About, Cadence, Choice, Commitment, Curve, Entity, Mind, OptionId, Scoring, ThinkCounter, think,
};

use crate::{
    minds::{Config, Placement, run},
    support::n,
};

fn mind(every: u32) -> Mind<'static> {
    Mind {
        cadence: Cadence::every(every).expect("a cadence"),
        commitment: Commitment {
            bonus: n(0),
            stay: 1000,
        },
        events: &["called"],
    }
}

/// Which of a group's characters score at a tick, by their place in the group.
fn scored(group: &[Choice], cadence: Cadence, tick: u64) -> Vec<usize> {
    (0..group.len())
        .filter(|&i| group[i].due(cadence, tick))
        .collect()
}

#[test]
fn a_growing_group_scores_evenly_across_its_ticks() {
    let cadence = Cadence::every(5).expect("a cadence");
    let mut counter = ThinkCounter::default();
    let mut group = Vec::new();
    for tick in 0..200_u64 {
        // Members join one by one at irregular ticks.
        if tick % 3 == 0 || tick % 7 == 0 {
            group.push(counter.join(tick));
        }
        let counts: Vec<usize> = (tick..tick + 5)
            .map(|t| scored(&group, cadence, t).len())
            .collect();
        let (low, high) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
        assert!(
            high - low <= 1,
            "tick {tick}: counts {counts:?} with {} members",
            group.len()
        );
    }
    assert_eq!(counter.0 as usize, group.len());
    assert!(group.len() > 60);
}

#[test]
fn a_spawn_or_despawn_moves_no_other_characters_turn() {
    let cadence = Cadence::every(4).expect("a cadence");
    let mut counter = ThinkCounter::default();
    let mut group: Vec<(u32, Choice)> = (0..10).map(|i| (i, counter.join(0))).collect();
    let turns = |group: &[(u32, Choice)]| -> Vec<(u32, Vec<u64>)> {
        group
            .iter()
            .map(|(id, choice)| (*id, (0..40).filter(|&t| choice.due(cadence, t)).collect()))
            .collect()
    };
    let before = turns(&group);
    group.remove(3);
    group.remove(6);
    group.push((10, counter.join(17)));
    let after = turns(&group);
    for (id, ticks) in &after {
        if let Some((_, earlier)) = before.iter().find(|(other, _)| other == id) {
            assert_eq!(ticks, earlier, "character {id} kept its turns");
        }
    }
    assert_eq!(
        after.last().unwrap().1,
        vec![2, 6, 10, 14, 18, 22, 26, 30, 34, 38]
    );
}

#[test]
fn done_sets_the_same_mark_and_between_scorings_the_current_option_stands() {
    let mind = mind(6);
    let mut choice = ThinkCounter(2).join(0);
    let mut scoring = Scoring::default();
    let option = OptionId(1);
    let score = |scoring: &mut Scoring| {
        let _ = scoring
            .score(option)
            .about(About::Entity(Entity(9)))
            .by("x", n(1), Curve::plain());
    };
    let mut scored_at = Vec::new();
    for tick in 1..=20_u64 {
        if tick == 9 {
            choice.done();
            assert!(choice.due(mind.cadence, tick));
        }
        let before = choice;
        let mut elapsed = None;
        let due = think(
            Entity(4),
            &mut choice,
            tick,
            &mind,
            &mut scoring,
            |view, scoring| {
                elapsed = Some(view.elapsed);
                score(scoring);
            },
            None,
        );
        if due {
            scored_at.push((tick, elapsed.unwrap()));
        } else {
            assert!(elapsed.is_none(), "no option scored between turns");
            assert_eq!(
                (choice.option, choice.about, choice.since),
                (before.option, before.about, before.since)
            );
        }
    }
    // Its number is 2 of 6: turns at 2, 8, 14 and 20, and out of turn at 9 after done, each told
    // the ticks since its last scoring.
    assert_eq!(scored_at, vec![(2, 2), (8, 6), (9, 1), (14, 5), (20, 6)]);
}

fn config(many: bool) -> Config {
    Config {
        many,
        ..Config::new(37, 5, 60)
    }
}

#[test]
fn each_tick_scores_the_same_characters_on_one_worker_many_and_after_a_rewind() {
    let one = run(&config(false));
    let many = run(&config(true));
    let rewound = run(&Config {
        rewind: true,
        ..config(true)
    });
    for (tick, ((a, b), c)) in one.iter().zip(&many).zip(&rewound).enumerate() {
        assert_eq!(a.scored, b.scored, "tick {}", tick + 1);
        assert_eq!(a.scored, c.scored, "tick {}", tick + 1);
        assert_eq!(a.digest, b.digest, "tick {}", tick + 1);
        assert_eq!(a.digest, c.digest, "tick {}", tick + 1);
        // 37 characters on a cadence of 5: seven or eight a tick, each its own number's turn.
        assert!(matches!(a.scored.len(), 7 | 8), "tick {}", tick + 1);
        assert!(
            a.scored
                .iter()
                .all(|&slot| (u32::try_from(tick).expect("few ticks") + 1) % 5 == slot % 5)
        );
        if tick >= 5 {
            assert!(a.elapsed.iter().all(|&e| e == 5), "told five ticks since");
        }
    }
}

#[test]
fn a_mark_scores_in_the_same_tick_above_the_pass_and_the_next_below_it() {
    // Character 3 thinks on ticks 3, 8, 13, ... with a cadence of 5. The rule marks it on tick
    // 5, inside its minimum stay of 1000 ticks.
    for placement in [Placement::Above, Placement::Below] {
        let config = Config {
            placement,
            stay: 1000,
            marks: vec![(5, 3)],
            ..Config::new(10, 5, 20)
        };
        let ticks = run(&config);
        let turns: Vec<u64> = (1..=20)
            .filter(|&t| {
                ticks[usize::try_from(t).expect("few ticks") - 1]
                    .scored
                    .contains(&3)
            })
            .collect();
        let out_of_turn = if placement == Placement::Above { 5 } else { 6 };
        assert_eq!(turns, vec![3, out_of_turn, 8, 13, 18], "{placement:?}");
        let at = &ticks[usize::try_from(out_of_turn).expect("few ticks") - 1];
        let i = at.scored.iter().position(|&s| s == 3).unwrap();
        assert_eq!(at.elapsed[i], out_of_turn - 3);
        // Others are untouched.
        assert_eq!(at.scored.len(), 3, "two on their turn and the marked one");
    }
}
