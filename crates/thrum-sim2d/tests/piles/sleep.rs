//! WP12.1 (2) to (4): a pile settles and sleeps and then costs no contact; a dropped ball
//! wakes the pile it lands on and not the other; a rule's impulse and a removed body wake
//! what they touch.
use super::{
    BALL, FIRST_POURED, Run, began, pour, rewind::rewound_as_straight, struck_and_removed,
    two_piles,
};

/// Pour, then require every body asleep within ten seconds of the last one landing, and
/// no contact solved for a second after that.
fn settles_and_sleeps(count: u128, mut run: Run) {
    let last = FIRST_POURED + count - 1;
    let mut landed = None;
    let mut asleep_at = None;
    while run.tick < run.plan.ticks {
        run.tick();
        if landed.is_none() && run.ids().any(|id| id == last) && began(&run, last) {
            landed = Some(run.tick);
        }
        let stats = run.scene.stats();
        if landed.is_some() && asleep_at.is_none() && stats.awake == 0 {
            asleep_at = Some(run.tick);
            break;
        }
    }
    let landed = landed.expect("the last circle landed");
    let asleep_at = asleep_at.expect("the pile slept");
    assert!(
        asleep_at - landed <= 600,
        "every body slept {} ticks after the last landed",
        asleep_at - landed
    );
    let poured: Vec<u128> = run.ids().filter(|&id| id >= FIRST_POURED).collect();
    assert_eq!(poured.len(), usize::try_from(count).expect("count"));
    assert!(poured.iter().all(|&id| run.body(id).is_asleep()));
    let contacts = run.scene.contacts.len();
    for _ in 0..60 {
        run.tick();
        let stats = run.scene.stats();
        assert_eq!(stats.solved, 0, "a sleeping pile solved a contact");
        assert_eq!(stats.awake, 0);
    }
    assert_eq!(
        run.scene.contacts.len(),
        contacts,
        "the pile kept its pairs"
    );
}

#[test]
fn two_hundred_circles_poured_into_a_box_settle_and_sleep() {
    settles_and_sleeps(200, Run::new(pour(200, 4)));
}

#[test]
#[ignore = "long: 2,000 circles stepped for about forty seconds of simulated time, three times"]
fn two_thousand_circles_poured_into_a_box_settle_and_sleep() {
    settles_and_sleeps(2_000, Run::new(pour(2_000, 10)));
    // WP12.1 (8) for the same pile: rewound eight ticks it steps as the straight run.
    assert!(
        rewound_as_straight(&pour(2_000, 10), 113) > 0,
        "the pile slept"
    );
}

#[test]
fn a_ball_wakes_the_pile_it_lands_on_and_not_the_other() {
    let mut run = Run::new(two_piles());
    let left: Vec<u128> = (10..16).collect();
    let right: Vec<u128> = (20..26).collect();
    for _ in 0..179 {
        run.tick();
    }
    assert!(
        left.iter()
            .chain(&right)
            .all(|&id| run.body(id).is_asleep()),
        "both piles sleep before the ball is dropped"
    );
    let mut woke = [false; 6];
    let mut landed = false;
    while run.tick < run.plan.ticks {
        run.tick();
        landed |= began(&run, BALL);
        for (index, &id) in left.iter().enumerate() {
            woke[index] |= !run.body(id).is_asleep();
        }
        for &id in &right {
            assert!(run.body(id).is_asleep(), "box {id} of the other pile woke");
        }
    }
    assert!(landed, "the ball landed on the pile");
    assert!(
        woke.iter().all(|&awake| awake),
        "the left pile woke whole: {woke:?}"
    );
}

#[test]
fn a_struck_sleeper_moves_and_a_stack_falls_when_its_base_is_removed() {
    let mut run = Run::new(struck_and_removed());
    for _ in 0..149 {
        run.tick();
    }
    assert!(
        (10..14).chain(20..24).all(|id| run.body(id).is_asleep()),
        "both stacks sleep"
    );
    let struck = run.body(13).position;
    let above = run.body(21).position;
    run.tick();
    assert!(run.body(13).position.x > struck.x, "the struck box moved");
    for _ in 0..90 {
        run.tick();
    }
    let fallen = run.body(21).position;
    assert!(
        above.y - fallen.y > super::n(0.9),
        "the stack fell when its base was removed: {above:?} to {fallen:?}"
    );
}
