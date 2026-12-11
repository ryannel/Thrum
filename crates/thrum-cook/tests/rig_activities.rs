//! ANIMATION WP8.6: the cooker admits a rig's default locomotion set, further sets under named
//! stances and activities mapped to clips played as a loop or once, records what the runtime
//! needs of each, and refuses what it cannot use by name.
#![expect(clippy::cast_precision_loss, reason = "phase sample counts are small")]
use std::fs;

use serde_json::{Value, json};
use thrum_asset::{
    AssetStore, Profile,
    animation::{ActivityRecord, Contact, LocomotionSet, LoopRole, MATCH_SAMPLES},
};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

use crate::locomotion_set::{clearing, source};

/// A cooker over a folder holding one clearing rig, `name`, with `set` as its locomotion source.
struct Kitchen {
    scratch: Scratch,
    cooker: Cooker,
    name: &'static str,
}

impl Kitchen {
    fn new(name: &'static str, set: &Value) -> (Self, CookReport) {
        let scratch = Scratch::new("rig-activities");
        let assets = scratch.join("assets");
        fs::create_dir(&assets).expect("source folder");
        fs::copy(
            clearing(&format!("assets/{name}.thanim")),
            assets.join(format!("{name}.thanim")),
        )
        .expect("rig");
        fs::write(
            assets.join(format!("{name}.thloco")),
            serde_json::to_vec(set).expect("JSON"),
        )
        .expect("set");
        let mut cooker = Cooker::open(CookConfig {
            source: assets,
            store: scratch.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("cooker");
        let report = cooker.cook_all().expect("cook");
        (
            Self {
                scratch,
                cooker,
                name,
            },
            report,
        )
    }

    fn replace(&mut self, set: &Value) -> CookReport {
        let path = self.scratch.join(format!("assets/{}.thloco", self.name));
        fs::write(&path, serde_json::to_vec(set).expect("JSON")).expect("set");
        self.cooker.cook_changed(&[path]).expect("cycle")
    }

    fn published(&self) -> LocomotionSet {
        let store = AssetStore::new(self.scratch.join("store"));
        let manifest = store
            .load_manifest(&store.read_head().expect("head").expect("published"))
            .expect("manifest");
        let product = manifest
            .resolve(&format!("{}/locomotion", self.name), &[Profile::Portable])
            .expect("product")
            .product;
        LocomotionSet::open(store.map(&product).expect("map")).expect("set")
    }
}

fn admitted(name: &'static str, set: &Value) -> LocomotionSet {
    let (kitchen, report) = Kitchen::new(name, set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    kitchen.published()
}

fn refusal(name: &'static str, set: &Value) -> String {
    let (_, report) = Kitchen::new(name, set);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    let (product, reason) = &report.failed[0];
    assert_eq!(product, &format!("{name}/locomotion"));
    reason.clone()
}

fn find(set: &LocomotionSet, name: &str) -> usize {
    set.loops()
        .iter()
        .position(|l| l.name() == name)
        .unwrap_or_else(|| panic!("{name} in the rig"))
}

#[test]
fn the_roe_rig_maps_each_activity_to_its_clip_with_its_contacts() {
    let set = admitted("roe", &source("assets/roe.thloco"));
    let names: Vec<&str> = set.activities().iter().map(ActivityRecord::name).collect();
    assert_eq!(names, ["drink", "lie-down", "get-up"]);
    let clip =
        |activity: &str| set.activities()[set.activity(activity).expect("named")].clip as usize;
    for (activity, clip_name, role, then) in [
        ("drink", "drink-start", LoopRole::Once, Some("drinking")),
        ("lie-down", "lie-down", LoopRole::Once, Some("lying")),
        ("get-up", "get-up", LoopRole::Once, None),
    ] {
        let index = clip(activity);
        assert_eq!(set.loops()[index].name(), clip_name);
        assert_eq!(set.loops()[index].role(), role);
        let follows = set.follows(index).map(|i| set.loops()[i].name().to_owned());
        assert_eq!(follows.as_deref(), then, "{activity}");
        if let Some(next) = set.follows(index) {
            assert_eq!(
                set.loops()[next].role(),
                LoopRole::Activity,
                "a loop follows"
            );
            assert_eq!(set.follows(next), None);
        }
    }
    // Every hoof stays where it stands through each activity: down for the whole clip.
    for name in ["drink-start", "drinking", "lie-down", "lying", "get-up"] {
        let index = find(&set, name);
        for leg in 0..set.legs().len() {
            assert_eq!(
                set.contact(index, leg),
                Contact {
                    start: 0.0,
                    end: 1.0
                },
                "{name}: {}",
                set.legs()[leg].name()
            );
        }
    }
    // The roe's locomotion is as it was: one set, its walk and trot, its turns.
    assert_eq!(set.set_count(), 1);
    assert_eq!(set.travel().len(), 2);
    assert!(set.turn(1.0).is_some() && set.turn(-1.0).is_some());
}

/// The number of feet down in both `from` at `a` and `to` at `b`.
fn same_down(from: &[Contact], to: &[Contact], a: f32, b: f32) -> usize {
    from.iter()
        .zip(to)
        .filter(|(x, y)| x.down(a) && y.down(b))
        .count()
}

#[test]
fn the_walkers_upright_and_crouched_sets_are_admitted_with_matching_phases_across_them() {
    let set = admitted("walker", &source("assets/walker.thloco"));
    assert_eq!(set.set_count(), 2);
    assert_eq!(set.stance("crouched"), Some(1));
    assert_eq!(set.stance("stalking"), None);
    let walk = find(&set, "walk");
    let crouch = find(&set, "crouch-walk");
    assert_eq!(set.travel_in(0), [walk]);
    assert_eq!(set.travel_in(1), [crouch]);
    assert_eq!(set.idle_in(0), Some(find(&set, "idle")));
    assert_eq!(set.idle_in(1), Some(find(&set, "crouch-idle")));
    assert_eq!(set.set_of(crouch), 1);
    assert!(set.loops()[crouch].own_speed() < set.loops()[walk].own_speed());
    let contacts = |index| -> Vec<Contact> {
        (0..set.legs().len())
            .map(|leg| set.contact(index, leg))
            .collect()
    };
    for (from, to) in [(walk, crouch), (crouch, walk)] {
        let (a, b) = (contacts(from), contacts(to));
        for i in 0..MATCH_SAMPLES {
            let phase = i as f32 / MATCH_SAMPLES as f32;
            let matched = set.matching_phase(from, to, phase).expect("both travel");
            // The test's own search of every phase for the most of the same feet down.
            let best = (0..1024)
                .map(|k| same_down(&a, &b, phase, k as f32 / 1024.0))
                .max()
                .expect("phases");
            assert_eq!(
                same_down(&a, &b, phase, matched),
                best,
                "{} at {phase} to {} at {matched}",
                set.loops()[from].name(),
                set.loops()[to].name()
            );
        }
    }
}

#[test]
fn a_rig_with_one_set_and_no_activity_is_admitted() {
    let mut set = source("assets/roe.thloco");
    set.as_object_mut().expect("source").remove("activities");
    let set = admitted("roe", &set);
    assert!(set.activities().is_empty());
    assert!(set.stances().is_empty());
    assert_eq!(set.set_count(), 1);
}

#[test]
fn a_stance_or_an_activity_named_twice_is_refused_by_name() {
    let mut set = source("assets/walker.thloco");
    let stance = set["stances"][0].clone();
    set["stances"].as_array_mut().expect("stances").push(stance);
    let reason = refusal("walker", &set);
    assert!(
        reason.contains("stance 'crouched' is named twice"),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    set["activities"]
        .as_array_mut()
        .expect("activities")
        .push(json!({"name": "drink", "clip": "lying", "play": "loop"}));
    let reason = refusal("roe", &set);
    assert!(
        reason.contains("activity 'drink' is named twice"),
        "{reason}"
    );
}

#[test]
fn a_set_or_an_activity_clip_off_the_skeletons_binding_is_refused_by_name() {
    let mut set = source("assets/walker.thloco");
    set["clips"]["crouch-walk"]["joints"][2] = json!("tail");
    let reason = refusal("walker", &set);
    assert!(
        reason.contains("clip 'crouch-walk' does not share the skeleton's binding"),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    for frame in set["clips"]["lying"]["poses"]
        .as_array_mut()
        .expect("frames")
    {
        frame.as_array_mut().expect("frame").pop();
    }
    let reason = refusal("roe", &set);
    assert!(
        reason.contains("clip 'lying' does not share the skeleton's binding"),
        "{reason}"
    );
}

#[test]
fn an_activity_clip_with_a_travelling_root_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    let frames = set["clips"]["get-up"]["poses"]
        .as_array_mut()
        .expect("frames");
    let count = frames.len();
    for (k, frame) in frames.iter_mut().enumerate() {
        frame[0][0][0] = json!(k as f64 / count as f64);
    }
    let reason = refusal("roe", &set);
    assert!(
        reason.contains("clip 'get-up' carries a travelling root"),
        "{reason}"
    );
}

#[test]
fn a_following_clip_the_rig_does_not_hold_or_one_named_to_follow_a_loop_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    set["activities"][1]["then"] = json!("sleeping");
    let reason = refusal("roe", &set);
    assert!(
        reason.contains(
            "activity 'lie-down' names clip 'sleeping' to follow it, which the rig does not hold"
        ),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    set["activities"]
        .as_array_mut()
        .expect("activities")
        .push(json!({"name": "rest", "clip": "lying", "play": "loop", "then": "get-up"}));
    let reason = refusal("roe", &set);
    assert!(
        reason.contains("activity 'rest' names clip 'get-up' to follow a loop"),
        "{reason}"
    );
}

#[test]
fn a_refused_rig_replacement_leaves_the_last_good_rig_in_use() {
    let good = source("assets/walker.thloco");
    let (mut kitchen, report) = Kitchen::new("walker", &good);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let before = kitchen.published();
    let mut bad = good.clone();
    let stance = bad["stances"][0].clone();
    bad["stances"].as_array_mut().expect("stances").push(stance);
    let report = kitchen.replace(&bad);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].1.contains("named twice"));
    let after = kitchen.published();
    assert_eq!(after.loops().len(), before.loops().len());
    assert_eq!(after.stance("crouched"), Some(1));
    assert_eq!(after.travel_in(1), before.travel_in(1));
}
