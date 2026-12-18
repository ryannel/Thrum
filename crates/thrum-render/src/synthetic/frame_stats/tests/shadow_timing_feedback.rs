//! PLATFORM-RUNTIME-WEB WP3: a Sun shadow pass with no caster draw is recorded as cleared,
//! owes no timestamp pair, and the rest of the frame still reaches the governor. Each
//! report is validated against the expectation retained with it, so a layout change while
//! an earlier report waits for collection cannot borrow or lend credit.

use super::super::*;
use crate::timing::PassTiming;

const NEAR: &str = "synthetic Sun shadow near";
const FAR: &str = "synthetic Sun shadow far";
const HORIZON: &str = "synthetic Sun horizon heights";
const REST: [&str; 4] = [
    "synthetic exposure resolve",
    "synthetic forward opaque",
    "synthetic transform history",
    "synthetic tone encode",
];

const SHADOWED: SceneTimingLayout = SceneTimingLayout {
    shadows: Shadows::Unculled,
    cascades: 2,
    ..super::TRANSFORMS
};

fn measured(names: &[&str]) -> Vec<PassTiming> {
    names
        .iter()
        .map(|&name| PassTiming {
            name: name.into(),
            category: crate::pass_key::tests::timing_of(name),
            nanoseconds: 2.0,
        })
        .collect()
}

fn cleared(names: &[&str]) -> Vec<Arc<str>> {
    names.iter().map(|&name| Arc::from(name)).collect()
}

fn with_rest(sun: &[&str]) -> Vec<PassTiming> {
    let mut names = sun.to_vec();
    names.extend(REST);
    measured(&names)
}

/// The remaining work a governor reads: forward and the whole timed scene.
fn remaining(
    passes: &[PassTiming],
    cleared: &[Arc<str>],
    layout: SceneTimingLayout,
) -> Option<f64> {
    validate_pass_timings(passes, cleared, false, layout)?;
    Some(crate::timing::SceneGpuTimings::new(passes).sum())
}

#[test]
fn populated_clear_only_and_omitted_layouts_yield_the_remaining_work() {
    // Populated: every Sun pass drew and was timed.
    let populated = with_rest(&[NEAR, FAR, HORIZON]);
    assert_eq!(remaining(&populated, &[], SHADOWED), Some(14.0));
    // Clear-only: no caster drew, every Sun pass ran as a clear without a pair, and the
    // rest of the frame is still measured.
    let rest = with_rest(&[]);
    let all_cleared = cleared(&[NEAR, FAR, HORIZON]);
    assert_eq!(remaining(&rest, &all_cleared, SHADOWED), Some(8.0));
    // Partial: the far cascade and horizon drew, the near cascade only cleared.
    let partial = with_rest(&[FAR, HORIZON]);
    assert_eq!(remaining(&partial, &cleared(&[NEAR]), SHADOWED), Some(12.0));
    // Omitted: a layout without Sun shadows records no Sun pass at all.
    assert_eq!(remaining(&rest, &[], super::TRANSFORMS), Some(8.0));
}

#[test]
fn a_layout_change_with_delayed_collection_validates_each_report_by_its_own_expectation() {
    // Submission A (populated) is still waiting for its map when submission B records
    // every Sun pass as cleared. Each pending report keeps the expectation recorded at
    // its own submission.
    let a = (with_rest(&[NEAR, FAR, HORIZON]), Vec::new(), SHADOWED);
    let b = (with_rest(&[]), cleared(&[NEAR, FAR, HORIZON]), SHADOWED);
    // B collects before A: both are valid against their own expectation.
    assert_eq!(remaining(&b.0, &b.1, b.2), Some(8.0));
    assert_eq!(remaining(&a.0, &a.1, a.2), Some(14.0));
    // Swapped expectations would give stale or missing credit: both are refused.
    assert_eq!(
        remaining(&a.0, &b.1, a.2),
        None,
        "A's timed Sun passes cannot also be cleared"
    );
    assert_eq!(
        remaining(&b.0, &a.1, b.2),
        None,
        "B owes Sun pairs it never recorded"
    );
    // An omitted-pass layout cannot accept B's cleared passes, nor A's pairs.
    assert_eq!(remaining(&b.0, &b.1, super::TRANSFORMS), None);
    assert_eq!(remaining(&a.0, &a.1, super::TRANSFORMS), None);
}

#[test]
fn missing_duplicated_or_misplaced_pairs_cannot_supply_feedback() {
    // Missing: the near cascade neither timed nor recorded as cleared.
    assert_eq!(remaining(&with_rest(&[FAR, HORIZON]), &[], SHADOWED), None);
    // Missing remaining work: forward is required even when every Sun pass cleared.
    let mut no_forward = with_rest(&[]);
    no_forward.retain(|pass| pass.name.as_ref() != REST[1]);
    assert_eq!(
        remaining(&no_forward, &cleared(&[NEAR, FAR, HORIZON]), SHADOWED),
        None
    );
    // Duplicates: timed and cleared, cleared twice, or timed twice.
    assert_eq!(
        remaining(
            &with_rest(&[NEAR, FAR, HORIZON]),
            &cleared(&[NEAR]),
            SHADOWED
        ),
        None
    );
    assert_eq!(
        remaining(
            &with_rest(&[FAR, HORIZON]),
            &cleared(&[NEAR, NEAR]),
            SHADOWED
        ),
        None
    );
    assert_eq!(
        remaining(&with_rest(&[NEAR, NEAR, FAR, HORIZON]), &[], SHADOWED),
        None
    );
    // Misplaced: only a Sun pass the layout expects may be cleared, in recording order.
    let mut no_opaque = with_rest(&[NEAR, FAR, HORIZON]);
    no_opaque.retain(|pass| pass.name.as_ref() != REST[1]);
    assert_eq!(remaining(&no_opaque, &cleared(&[REST[1]]), SHADOWED), None);
    assert_eq!(
        remaining(
            &with_rest(&[NEAR, HORIZON]),
            &cleared(&[FAR, NEAR]),
            SHADOWED
        ),
        None
    );
    let three = SceneTimingLayout {
        cascades: 3,
        ..SHADOWED
    };
    assert_eq!(
        remaining(
            &with_rest(&[NEAR, FAR, HORIZON]),
            &cleared(&["synthetic Sun cascade 7"]),
            three
        ),
        None,
        "a cleared pass outside the layout's cascades"
    );
}
