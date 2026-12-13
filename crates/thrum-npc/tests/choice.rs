//! A scored choice commits as the design says: compensated products, response curves, the
//! winner and its ties, the bonus, the minimum stay, a hold and done.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, Cadence, Choice, Commitment, Curve, Entity, Mind, OptionId, Owner, Reason, Scoring,
    Shape, SpotRef, ThinkCounter, Why, compensate, think,
};

use crate::support::n;

fn thousandths(value: N) -> i32 {
    (value * n(1000)).round().to_i32()
}

fn ratio(numerator: i32, denominator: i32) -> N {
    n(numerator) / n(denominator)
}

#[test]
fn every_curve_gives_its_stated_values_at_both_ends_and_the_middle() {
    let half = ratio(1, 2);
    let root = half.sqrt();
    let quarter = ratio(1, 4);
    // Shape: (from, middle, to) rising.
    let shapes = [
        (Shape::Linear, N::ZERO, half, N::ONE),
        (Shape::Square, N::ZERO, quarter, N::ONE),
        (Shape::Root, N::ZERO, root, N::ONE),
        (Shape::Smooth, N::ZERO, half, N::ONE),
        (Shape::Step, N::ZERO, N::ONE, N::ONE),
    ];
    for (shape, start, middle, end) in shapes {
        let rising = Curve::rising(n(10), n(30)).shaped(shape);
        assert_eq!(rising.value(n(10)), start, "{shape:?} rising at its start");
        assert_eq!(
            rising.value(n(20)),
            middle,
            "{shape:?} rising at its middle"
        );
        assert_eq!(rising.value(n(30)), end, "{shape:?} rising at its end");
        // Beyond the ends it holds the end values.
        assert_eq!(rising.value(n(-5)), start);
        assert_eq!(rising.value(n(99)), end);
        let falling = Curve::falling(n(10), n(30)).shaped(shape);
        assert_eq!(falling.value(n(10)), end, "{shape:?} falling at its start");
        assert_eq!(
            falling.value(n(20)),
            middle,
            "{shape:?} falling at its middle"
        );
        assert_eq!(falling.value(n(30)), start, "{shape:?} falling at its end");
    }
    assert_eq!(Curve::plain().value(ratio(3, 10)), ratio(3, 10));
}

/// The score of one candidate with `count` considerations, each with a curve output of `value`.
fn score_of(value: N, count: usize) -> N {
    let mut scoring = Scoring::default();
    let mut choice = Choice::default();
    let mind = mind(0, 0);
    let mut why = Why::default();
    think(
        Entity(1),
        &mut choice,
        0,
        &mind,
        &mut scoring,
        |_, scoring| {
            let mut candidate = scoring.score(OptionId(0));
            for _ in 0..count {
                candidate = candidate.by("value", value, Curve::plain());
            }
        },
        Some(&mut why),
    );
    let score = why.candidates[0].score;
    let product = (0..count).fold(N::ONE, |p, _| p * compensate(value, count));
    assert_eq!(score, product);
    score
}

#[test]
fn a_score_is_the_product_of_considerations_compensated_for_their_count() {
    let half = ratio(1, 2);
    let most = ratio(9, 10);
    assert_eq!(thousandths(score_of(half, 2)), 391);
    assert_eq!(thousandths(score_of(half, 6)), 126);
    assert_eq!(thousandths(score_of(most, 2)), 893);
    assert_eq!(thousandths(score_of(most, 6)), 859);
    for value in [half, most] {
        let compensated = score_of(value, 6) / score_of(value, 2);
        let plain = (0..6).fold(N::ONE, |p, _| p * value) / (value * value);
        assert!(
            (N::ONE - compensated).abs() < (N::ONE - plain).abs(),
            "{value:?}: compensated {compensated:?}, plain {plain:?}"
        );
    }
    assert_eq!(score_of(N::ONE, 2), N::ONE);
    assert_eq!(score_of(N::ONE, 6), N::ONE);
    // One consideration of zero gives zero.
    let mut scoring = Scoring::default();
    let mut why = Why::default();
    think(
        Entity(1),
        &mut Choice::default(),
        0,
        &mind(0, 0),
        &mut scoring,
        |_, scoring| {
            let _ = scoring
                .score(OptionId(0))
                .by("high", N::ONE, Curve::plain())
                .by("none", N::ZERO, Curve::plain())
                .by("high", N::ONE, Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.candidates[0].score, N::ZERO);
}

const GRAZE: OptionId = OptionId(0);
const DRINK: OptionId = OptionId(1);
const REST: OptionId = OptionId(2);

fn water(index: u16) -> About {
    About::Spot(SpotRef {
        owner: Owner::Piece(0),
        index,
    })
}

fn mind(bonus_hundredths: i32, stay: u32) -> Mind<'static> {
    Mind {
        cadence: Cadence::every(1).expect("a cadence"),
        commitment: Commitment {
            bonus: ratio(bonus_hundredths, 100),
            stay,
        },
        events: &["startled"],
    }
}

/// Values the fixture's considerations read: graze, drink at each of three spots, rest.
#[derive(Clone, Copy)]
struct World {
    graze: N,
    drink: [N; 3],
    rest: N,
}

fn world(graze: i32, drink: [i32; 3], rest: i32) -> World {
    World {
        graze: ratio(graze, 100),
        drink: drink.map(|d| ratio(d, 100)),
        rest: ratio(rest, 100),
    }
}

/// One character with three options, drink scored once for each of three targets. Each candidate
/// has one consideration, so its score is its read.
fn scores(world: World) -> impl FnOnce(&thrum_npc::ThinkView, &mut Scoring) {
    move |_, scoring| {
        let _ = scoring
            .score(GRAZE)
            .by("hunger", world.graze, Curve::plain());
        for (i, drink) in world.drink.into_iter().enumerate() {
            let _ = scoring
                .score(DRINK)
                .about(water(u16::try_from(i).expect("three")))
                .by("thirst", drink, Curve::plain());
        }
        let _ = scoring.score(REST).by("tired", world.rest, Curve::plain());
    }
}

struct Fixture {
    choice: Choice,
    scoring: Scoring,
    mind: Mind<'static>,
}

impl Fixture {
    fn new(bonus_hundredths: i32, stay: u32) -> Self {
        Self {
            choice: ThinkCounter::default().join(0),
            scoring: Scoring::default(),
            mind: mind(bonus_hundredths, stay),
        }
    }

    fn think(&mut self, tick: u64, world: World) -> Why {
        let mut why = Why::default();
        assert!(think(
            Entity(4),
            &mut self.choice,
            tick,
            &self.mind,
            &mut self.scoring,
            scores(world),
            Some(&mut why),
        ));
        why
    }

    fn current(&self) -> (Option<OptionId>, About) {
        (self.choice.option, self.choice.about)
    }
}

#[test]
fn the_highest_wins_with_ties_to_the_earlier_option_then_the_earlier_target() {
    let mut f = Fixture::new(0, 0);
    let why = f.think(1, world(30, [20, 60, 40], 10));
    assert_eq!(f.current(), (Some(DRINK), water(1)));
    assert_eq!(why.reason, Some(Reason::Highest));
    assert_eq!(
        (f.choice.previous, f.choice.changed, f.choice.since),
        (None, true, 1)
    );
    // Equal scores: drink at spots 0 and 2 tie and beat graze; the earlier target wins.
    f.think(2, world(30, [70, 20, 70], 10));
    assert_eq!(f.current(), (Some(DRINK), water(0)));
    assert_eq!(
        f.choice.previous,
        Some(DRINK),
        "a new target of the same option"
    );
    // Equal scores across options: the earlier option.
    f.think(3, world(80, [20, 20, 20], 80));
    assert_eq!(f.current(), (Some(GRAZE), About::Nothing));
    assert_eq!((f.choice.previous, f.choice.changed), (Some(DRINK), true));
    f.think(4, world(80, [20, 20, 20], 80));
    assert!(!f.choice.changed, "kept, so not changed this tick");
    assert_eq!(f.choice.since, 3);
}

#[test]
fn a_challenger_must_beat_the_current_candidate_by_more_than_the_bonus() {
    let mut f = Fixture::new(15, 0);
    f.think(1, world(50, [10, 10, 10], 10));
    assert_eq!(f.current().0, Some(GRAZE));
    // Rest beats graze by 0.10, less than the bonus of 0.15.
    let why = f.think(2, world(50, [10, 10, 10], 60));
    assert_eq!(f.current().0, Some(GRAZE));
    assert_eq!(why.reason, Some(Reason::Bonus));
    assert_eq!(why.highest, Some(4));
    // By 0.20: rest wins.
    let why = f.think(3, world(50, [10, 10, 10], 70));
    assert_eq!(f.current().0, Some(REST));
    assert_eq!(why.reason, Some(Reason::Highest));
    // The bonus is for the same candidate: drink at another spot is a challenger.
    f.think(4, world(10, [80, 10, 10], 10));
    assert_eq!(f.current(), (Some(DRINK), water(0)));
    let why = f.think(5, world(10, [80, 90, 10], 10));
    assert_eq!(f.current(), (Some(DRINK), water(0)), "kept by the bonus");
    assert_eq!(why.reason, Some(Reason::Bonus));
}

#[test]
fn within_the_minimum_stay_the_current_candidate_stays_whatever_the_scores() {
    let mut f = Fixture::new(0, 10);
    f.think(1, world(50, [10, 10, 10], 10));
    for tick in 2..11 {
        let why = f.think(tick, world(0, [10, 10, 10], 100));
        assert_eq!(f.current().0, Some(GRAZE), "tick {tick}");
        assert_eq!(why.reason, Some(Reason::Stay));
        assert_eq!(why.stood, Some((tick - 1, 10)));
    }
    let why = f.think(11, world(0, [10, 10, 10], 100));
    assert_eq!(f.current().0, Some(REST), "the stay of ten ticks is over");
    assert_eq!(why.reason, Some(Reason::Highest));
}

#[test]
fn a_held_choice_is_not_scored_until_the_game_lets_go() {
    let mut f = Fixture::new(0, 0);
    f.think(1, world(50, [10, 10, 10], 10));
    f.choice.hold(DRINK, water(2), 2);
    assert_eq!(f.current(), (Some(DRINK), water(2)));
    assert!(f.choice.changed);
    for tick in 3..8 {
        let why = f.think(tick, world(90, [10, 10, 10], 10));
        assert_eq!(f.current(), (Some(DRINK), water(2)), "tick {tick}");
        assert_eq!(why.reason, Some(Reason::Held));
        assert!(why.candidates.is_empty(), "nothing is scored");
    }
    f.choice.let_go();
    let why = f.think(8, world(90, [10, 10, 10], 10));
    assert_eq!(f.current().0, Some(GRAZE), "the next scoring may change it");
    assert_eq!(why.reason, Some(Reason::Highest));
}

#[test]
fn after_done_the_next_scoring_has_no_bonus_and_no_minimum_stay() {
    let mut f = Fixture::new(30, 20);
    f.think(1, world(10, [80, 10, 10], 10));
    assert_eq!(f.current(), (Some(DRINK), water(0)));
    // Inside the stay and inside the bonus, graze cannot win.
    f.think(2, world(60, [50, 10, 10], 10));
    assert_eq!(f.current().0, Some(DRINK));
    f.choice.done();
    let why = f.think(3, world(60, [50, 10, 10], 10));
    assert_eq!(
        f.current().0,
        Some(GRAZE),
        "done, inside what was the minimum stay"
    );
    assert_eq!(why.reason, Some(Reason::Done));
    // Bonus and stay apply again to the new choice.
    let why = f.think(4, world(10, [80, 10, 10], 10));
    assert_eq!(f.current().0, Some(GRAZE));
    assert_eq!(why.reason, Some(Reason::Stay));
}

#[test]
fn an_event_mark_ends_the_minimum_stay_and_keeps_the_bonus() {
    let mut f = Fixture::new(15, 20);
    f.think(1, world(50, [10, 10, 10], 10));
    f.choice.think_now(0);
    let why = f.think(2, world(50, [10, 10, 10], 70));
    assert_eq!(f.current().0, Some(REST));
    assert_eq!(why.reason, Some(Reason::Event("startled")));
    f.choice.think_now(0);
    let why = f.think(3, world(70, [10, 10, 10], 60));
    assert_eq!(f.current().0, Some(REST), "the bonus still keeps it");
    assert_eq!(why.reason, Some(Reason::Event("startled")));
    assert!(why.kept_by_bonus);
}
