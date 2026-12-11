//! ANIMATION WP2.5: the cooker admits a skeleton's look chain of neck and head joints, each with
//! a share and a limit, and refuses one that does not fit the skeleton by name.
use serde_json::json;
use thrum_asset::animation::MAX_LOOK_LIMIT;

use crate::locomotion_set::{Kitchen, refusal, source};

#[test]
fn the_clearing_rig_admits_its_look_chain() {
    let (kitchen, report) = Kitchen::new(&source("assets/roe.thloco"));
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (set, skeleton) = kitchen.published();
    let look = set.look();
    assert_eq!(look.len(), 2, "neck and head");
    assert_eq!(
        skeleton.joints()[look[1].joint as usize].parent,
        look[0].joint,
        "the head is the neck's child"
    );
    assert!(
        look.iter()
            .all(|j| j.share > 0.0 && j.share <= 1.0 && j.limit > 0.0 && j.limit <= MAX_LOOK_LIMIT)
    );
}

#[test]
fn a_set_with_no_look_chain_is_admitted() {
    let mut set = source("assets/roe.thloco");
    set.as_object_mut().expect("source").remove("look");
    let (kitchen, report) = Kitchen::new(&set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(kitchen.published().0.look().is_empty());
}

#[test]
fn a_look_chain_that_is_not_a_parent_to_child_run_is_refused_by_name() {
    // The spine is the neck's parent, not the head's child.
    let mut set = source("assets/roe.thloco");
    set["look"] = json!([
        {"joint": "head", "share": 0.5, "limit": 0.5},
        {"joint": "spine", "share": 0.5, "limit": 0.5},
    ]);
    let reason = refusal(&set);
    assert!(
        reason.contains("look chain is not a parent-to-child run in the skeleton at 'spine'"),
        "{reason}"
    );
    // Skipping the neck breaks the run as well.
    let mut set = source("assets/roe.thloco");
    set["look"] = json!([
        {"joint": "spine", "share": 0.5, "limit": 0.5},
        {"joint": "head", "share": 0.5, "limit": 0.5},
    ]);
    let reason = refusal(&set);
    assert!(
        reason.contains("look chain is not a parent-to-child run in the skeleton at 'head'"),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    set["look"][0]["joint"] = json!("tail");
    let reason = refusal(&set);
    assert!(
        reason.contains("look joint 'tail' is not in the skeleton"),
        "{reason}"
    );
}

#[test]
fn a_share_or_limit_outside_the_range_is_refused_by_name() {
    for (share, limit, said) in [
        (0.0, 0.5, "look joint 'neck' share 0 is outside (0, 1]"),
        (1.5, 0.5, "look joint 'neck' share 1.5 is outside (0, 1]"),
        (-0.2, 0.5, "look joint 'neck' share -0.2 is outside (0, 1]"),
        (0.5, 0.0, "look joint 'neck' limit 0 is outside"),
        (0.5, 2.0, "look joint 'neck' limit 2 is outside"),
        (0.5, -0.3, "look joint 'neck' limit -0.3 is outside"),
    ] {
        let mut set = source("assets/roe.thloco");
        set["look"][0]["share"] = json!(share);
        set["look"][0]["limit"] = json!(limit);
        let reason = refusal(&set);
        assert!(reason.contains(said), "{reason}");
    }
}

#[test]
fn a_refused_look_chain_replacement_leaves_the_last_good_set_in_use() {
    let good = source("assets/roe.thloco");
    let (mut kitchen, report) = Kitchen::new(&good);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let mut bad = good.clone();
    bad["look"][1]["limit"] = json!(3.0);
    let report = kitchen.replace(&bad);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].1.contains("look joint 'head' limit 3"));
    let (set, _) = kitchen.published();
    assert_eq!(set.look().len(), 2);
    assert!((set.look()[1].limit - 0.8).abs() < 1e-6);
}
