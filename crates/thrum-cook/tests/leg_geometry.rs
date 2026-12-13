//! Leg errors reach the author with the name used in the locomotion source.
use crate::locomotion_set::{Kitchen, source};
use serde_json::{Value, json};

fn refusal(rig: &Value) -> String {
    let (_, report) = Kitchen::with_rig(
        &source("assets/roe.thloco"),
        &serde_json::to_vec(rig).expect("rig JSON"),
    );
    report
        .failed
        .into_iter()
        .find(|(name, _)| name == "roe/locomotion")
        .expect("locomotion refused")
        .1
}

#[test]
fn the_foot_with_an_unsolvable_leg_is_named() {
    let mut rig = source("assets/roe.thanim");
    assert_eq!(rig["joints"][6]["name"], "front--1/lower");
    let lower = rig["joints"][7]["rest"][0][1]
        .as_f64()
        .expect("hoof offset");
    for length in [0.0, lower / 2000.0] {
        rig["joints"][6]["rest"][0] = json!([0, length, 0]);
        let error = refusal(&rig);
        assert!(
            error.contains("foot 'fore-left'") && error.contains("length"),
            "{error}"
        );
    }
}

#[test]
fn empty_rig_has_no_root() {
    let error = refusal(&json!({"joints":[]}));
    assert!(error.contains("no joints"), "{error}");
}
