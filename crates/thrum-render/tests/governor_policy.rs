//! The governor consumes virtual host time and explicitly marked observations.

use std::time::Duration;
use thrum_render::{
    governor::{
        ChangeReason, DisplayRecord, FrameCost, Governor, Limit, ThermalState, TimingSource,
    },
    synthetic::RenderScale,
};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn display(interval: u64) -> DisplayRecord {
    DisplayRecord {
        interval: ms(interval),
        thermal: ThermalState::Nominal,
    }
}

fn cost(ms_work: u64, source: TimingSource) -> FrameCost {
    FrameCost {
        elapsed: ms(ms_work),
        scale_dependent: ms(ms_work),
        processor: Duration::ZERO,
        world: Duration::ZERO,
        updates: 0,
        source,
    }
}

fn observe(policy: &mut Governor, order: u64, duration: u64) {
    policy.observe(order, policy.mark(), cost(duration, TimingSource::Gpu));
}

#[test]
fn panic_requires_three_consecutive_over_budget_frames() {
    let mut policy = Governor::new(RenderScale::Native, display(16));
    for (order, duration) in [(1, 15), (2, 15), (3, 13), (4, 15), (5, 15)] {
        observe(&mut policy, order, duration);
        assert!(!policy.commit(ms(order * 16)));
    }
    observe(&mut policy, 6, 15);
    assert!(policy.commit(ms(96)));
    assert_eq!(policy.state().scale, RenderScale::Percent85);
    assert_eq!(policy.state().reason, ChangeReason::OverBudget);
}

#[test]
fn refresh_changes_the_budget_without_committing_quality() {
    let mut policy = Governor::new(RenderScale::Native, display(20));
    for order in 1..13 {
        observe(&mut policy, order, 12);
        assert!(!policy.commit(ms(order * 20)));
    }
    observe(&mut policy, 13, 18);
    observe(&mut policy, 14, 18);
    let old_budget_mark = policy.mark();
    let before = policy.state();
    assert_eq!(policy.budget(), ms(17));
    policy.boundary(ms(260), display(10), false);
    assert_eq!(policy.budget(), Duration::from_micros(8500));
    assert_eq!(policy.state(), before);
    policy.observe(15, old_budget_mark, cost(18, TimingSource::Gpu));
    for order in 16..19 {
        observe(&mut policy, order, 12);
        assert_eq!(policy.commit(ms(260 + (order - 15) * 10)), order == 18);
    }
    assert_eq!(policy.state().scale, RenderScale::Percent85);
}

#[test]
fn recovery_has_a_deadband_and_a_one_step_minimum_period() {
    let mut policy = Governor::new(RenderScale::Percent67, display(20));
    for order in 1..15 {
        observe(&mut policy, order, 16);
        assert!(!policy.commit(ms(order * 200)));
    }
    let stable_start = 3000;
    for order in 15..27 {
        observe(&mut policy, order, 10);
        assert_eq!(
            policy.commit(ms(stable_start + (order - 15) * 20)),
            order == 26
        );
    }
    assert_eq!(policy.state().scale, RenderScale::Percent75);
    for order in 27..40 {
        observe(&mut policy, order, 10);
    }
    assert!(!policy.commit(ms(4219)));
    assert!(policy.commit(ms(4220)));
    assert_eq!(policy.state().scale, RenderScale::Percent85);
    assert_eq!(policy.state().reason, ChangeReason::Recovery);
}

#[test]
fn scale_recovery_projects_work_at_the_thermal_tier_floor() {
    let mut record = display(16);
    record.thermal = ThermalState::Fair;
    let mut policy = Governor::new(RenderScale::Percent85, record);
    assert!(policy.commit(ms(16)));
    assert_eq!(policy.state().tier, 1);

    for order in 1..=12 {
        observe(&mut policy, order, 11);
        assert!(!policy.commit(ms(1016 + order * 16)));
    }
    for order in 13..=24 {
        observe(&mut policy, order, 8);
        assert_eq!(policy.commit(ms(1016 + order * 16)), order == 24);
    }
    assert_eq!(policy.state().scale, RenderScale::Native);
    assert_eq!(policy.state().tier, 1);
}

fn build_hold(switched: bool) {
    let mut policy = Governor::new(RenderScale::Percent85, display(16));
    let committed = policy.state();
    observe(&mut policy, 1, 15);
    observe(&mut policy, 2, 15);
    let before_build = policy.mark();
    policy.boundary(ms(40), display(16), true);
    let building = policy.mark();
    assert!(building.held());
    observe(&mut policy, 3, 15);
    policy.observe_missed(building, 20, false);
    assert!(!policy.commit(ms(1000)));
    let mut next = 4;
    if switched {
        policy.boundary(ms(1200), display(16), true);
        let first = policy.mark();
        assert!(first.held());
        observe(&mut policy, next, 15);
        policy.observe_missed(first, 20, false);
        assert!(!policy.commit(ms(1200)));
        next += 1;
    }
    assert_eq!(policy.state(), committed);
    policy.boundary(ms(1300), display(16), false);
    policy.observe(next, before_build, cost(15, TimingSource::Gpu));
    policy.observe(next + 1, building, cost(15, TimingSource::Gpu));
    policy.observe_missed(building, 20, false);
    assert!(!policy.commit(ms(1300)));
    for index in 0..3 {
        observe(&mut policy, next + 2 + index, 15);
        assert_eq!(policy.commit(ms(1316 + index * 16)), index == 2);
    }
    assert_eq!(policy.state().scale, RenderScale::Percent75);
}

#[test]
fn a_failed_or_cancelled_build_reopens_on_the_retained_generation() {
    build_hold(false);
}

#[test]
fn a_switch_excludes_the_first_frame_of_the_new_generation() {
    build_hold(true);
}

#[test]
fn counted_display_link_misses_are_a_separate_pressure_source() {
    let mut policy = Governor::new(RenderScale::Native, display(16));
    policy.observe_missed(policy.mark(), 2, false);
    policy.observe_missed(policy.mark(), 0, true);
    policy.observe_missed(policy.mark(), 2, false);
    assert!(!policy.commit(ms(40)));
    policy.observe_missed(policy.mark(), 1, false);
    assert!(policy.commit(ms(50)));
    assert_eq!(policy.source(), Some(TimingSource::DisplayLink));
}

/// A display that misses while the graphics chip was timed and had room is not the chip's fault.
#[test]
fn a_miss_that_the_graphics_chip_did_not_cause_costs_no_quality() {
    let mut policy = Governor::new(RenderScale::Native, display(16));
    for order in 1..40 {
        observe(&mut policy, order, 5);
        policy.observe_missed(policy.mark(), 4, false);
        assert!(!policy.commit(ms(order * 16)));
    }
    assert_eq!(policy.state().limit, Limit::Elsewhere);
    assert_eq!(policy.state().scale, RenderScale::Native);
}

/// A game with no margin left and a display that misses refreshes shows every second one, although
/// each picture alone would have fitted. With a margin the misses are somebody else's.
#[test]
fn missed_refreshes_cost_the_rate_only_where_the_game_has_no_margin() {
    let refreshes_after = |processor| {
        let mut policy = Governor::new(RenderScale::Native, display(8));
        for order in 1..=120 {
            let cost = FrameCost {
                processor: Duration::from_micros(processor),
                ..cost(2, TimingSource::Gpu)
            };
            policy.observe(order, policy.mark(), cost);
            policy.observe_missed(policy.mark(), u64::from(order % 3 == 0), order % 3 != 0);
            policy.commit(ms(order * 8));
        }
        policy.state().refreshes
    };
    assert_eq!(refreshes_after(7_500), 2);
    assert_eq!(refreshes_after(3_000), 1);
}

#[test]
fn a_page_whose_display_turned_slower_keeps_its_picture() {
    // Every picture now stays for 16 ms on what was a 120 Hz display.
    let quality_after = |finished| {
        let mut policy = Governor::new(RenderScale::Native, display(8));
        for order in 1..40 {
            let cost = policy.animation_frame(ms(16), ms(1), finished);
            policy.observe(order, policy.mark(), cost);
            policy.commit(ms(order * 16));
        }
        (policy.state().scale, policy.state().limit)
    };
    // The chip had each one ready in 3 ms, so a smaller one would stay as long.
    assert_eq!(
        quality_after(Some(ms(3))),
        (RenderScale::Native, Limit::Nothing)
    );
    // It took 12, or nobody knows: then the picture gives way.
    for slow in [Some(ms(12)), None] {
        let (scale, limit) = quality_after(slow);
        assert!(
            scale.percent() < 100 && limit == Limit::Graphics,
            "{slow:?}"
        );
    }
}

#[test]
fn animation_frame_budget_allows_idle_at_the_display_cadence() {
    let mut policy = Governor::new(RenderScale::Native, display(16));
    for order in 1..15 {
        policy.observe(order, policy.mark(), cost(16, TimingSource::AnimationFrame));
        assert!(!policy.commit(ms(order * 16)));
    }
    for order in 15..18 {
        policy.observe(order, policy.mark(), cost(32, TimingSource::AnimationFrame));
        assert_eq!(policy.commit(ms(order * 32)), order == 17);
    }
}
