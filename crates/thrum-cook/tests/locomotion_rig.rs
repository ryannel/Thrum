//! ANIMATION WP1.8: the cooker admits each named foot's leg chain and the joints that bend into
//! a turn, and refuses what does not fit the skeleton by name.
use serde_json::json;
use thrum_asset::animation::MAX_BEND_LIMIT;

use crate::locomotion_set::{Kitchen, refusal, source};

#[test]
fn the_clearing_rig_admits_its_legs_and_bending_joints() {
    let (kitchen, report) = Kitchen::new(&source("assets/roe.thloco"));
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (set, skeleton) = kitchen.published();
    assert_eq!(set.legs().len(), 4);
    for leg in set.legs() {
        assert_eq!(
            leg.segments,
            2,
            "{} has an upper and a lower segment",
            leg.name()
        );
        for pair in leg.chain().windows(2) {
            assert_eq!(skeleton.joints()[pair[1] as usize].parent, pair[0]);
        }
    }
    assert_eq!(set.bends().len(), 3, "spine, neck and head");
    assert!(
        set.bends()
            .iter()
            .all(|b| b.share > 0.0 && b.limit <= MAX_BEND_LIMIT)
    );
}

#[test]
fn a_three_segment_hind_leg_is_admitted() {
    // The fixture's legs have two segments. Starting a chain at the body makes three.
    let mut set = source("assets/roe.thloco");
    set["feet"][3]["chain"]
        .as_array_mut()
        .expect("chain")
        .insert(0, json!("body"));
    let (kitchen, report) = Kitchen::new(&set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (set, _) = kitchen.published();
    assert_eq!(set.legs()[3].segments, 3);
}

#[test]
fn a_set_that_names_no_bending_joints_is_admitted() {
    let mut set = source("assets/roe.thloco");
    set["bend"] = json!([]);
    let (kitchen, report) = Kitchen::new(&set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(kitchen.published().0.bends().is_empty());
}

#[test]
fn a_chain_that_is_not_a_parent_to_child_run_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    set["feet"][0]["chain"] = json!(["front--1/upper", "front-1/lower", "front--1/hoof"]);
    let reason = refusal(&set);
    assert!(
        reason.contains("foot 'fore-left' chain is not a parent-to-child run"),
        "{reason}"
    );
}

#[test]
fn legs_of_one_segment_or_more_than_three_are_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    set["feet"][1]["chain"] = json!(["front-1/lower", "front-1/hoof"]);
    let reason = refusal(&set);
    assert!(
        reason.contains("foot 'fore-right' has a leg of 1 segments; a leg has two or three"),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    set["feet"][2]["chain"] = json!([
        "root",
        "body",
        "hind--1/upper",
        "hind--1/lower",
        "hind--1/hoof"
    ]);
    let reason = refusal(&set);
    assert!(
        reason.contains("foot 'hind-left' has a leg of 4 segments; a leg has two or three"),
        "{reason}"
    );
}

#[test]
fn a_foot_named_twice_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    set["feet"][1]["name"] = json!("fore-left");
    let reason = refusal(&set);
    assert!(
        reason.contains("foot 'fore-left' is named twice"),
        "{reason}"
    );
}

#[test]
fn a_share_or_limit_outside_the_range_is_refused_by_name() {
    for (share, limit, said) in [
        (
            1.5,
            0.3,
            "bending joint 'spine' share 1.5 is outside 0 to 1",
        ),
        (
            -0.1,
            0.3,
            "bending joint 'spine' share -0.1 is outside 0 to 1",
        ),
        (0.4, 0.0, "bending joint 'spine' limit 0 is outside"),
        (0.4, 2.0, "bending joint 'spine' limit 2 is outside"),
    ] {
        let mut set = source("assets/roe.thloco");
        set["bend"][0]["share"] = json!(share);
        set["bend"][0]["limit"] = json!(limit);
        let reason = refusal(&set);
        assert!(reason.contains(said), "{reason}");
    }
}

#[test]
fn a_refused_rig_replacement_leaves_the_last_good_set_in_use() {
    let good = source("assets/roe.thloco");
    let (mut kitchen, report) = Kitchen::new(&good);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let mut bad = good.clone();
    bad["bend"][1]["share"] = json!(3.0);
    let report = kitchen.replace(&bad);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].1.contains("bending joint 'neck' share 3"));
    let (set, _) = kitchen.published();
    assert_eq!(set.bends().len(), 3);
    assert!((set.bends()[1].share - 0.35).abs() < 1e-6);
}
