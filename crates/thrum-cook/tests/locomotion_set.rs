//! ANIMATION WP1.4: the cooker turns in-place loops on one skeleton into a locomotion set.
#![expect(
    clippy::cast_possible_truncation,
    reason = "authored JSON numbers read as f32"
)]
use std::{fs, path::Path};

use serde_json::{Value, json};
use thrum_asset::{
    AssetStore, Profile,
    animation::{Contact, LocomotionSet, LoopRole, MATCH_SAMPLES, Skeleton},
};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

/// Strides and turn angles agree with the generator's authored values within this share.
const COVER_TOLERANCE: f32 = 0.03;
/// Contact landings and lifts agree with the generator's within this part of the cycle.
const CONTACT_TOLERANCE: f32 = 0.04;

pub(crate) fn clearing(file: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/clearing")
        .join(file)
}

pub(crate) fn source(file: &str) -> Value {
    serde_json::from_slice(&fs::read(clearing(file)).expect("clearing fixture")).expect("JSON")
}

/// A cooker over a folder holding the clearing's rig and `set` as its locomotion source.
pub(crate) struct Kitchen {
    pub(crate) scratch: Scratch,
    pub(crate) cooker: Cooker,
}

impl Kitchen {
    pub(crate) fn new(set: &Value) -> (Self, CookReport) {
        Self::with_rig(set, &fs::read(clearing("assets/roe.thanim")).expect("rig"))
    }

    pub(crate) fn with_rig(set: &Value, rig: &[u8]) -> (Self, CookReport) {
        let scratch = Scratch::new("locomotion-set");
        let assets = scratch.join("assets");
        fs::create_dir(&assets).expect("source folder");
        fs::write(assets.join("roe.thanim"), rig).expect("rig");
        fs::write(
            assets.join("roe.thloco"),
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
        (Self { scratch, cooker }, report)
    }

    /// Replace the set's source and cook the change.
    pub(crate) fn replace(&mut self, set: &Value) -> CookReport {
        let path = self.scratch.join("assets/roe.thloco");
        fs::write(&path, serde_json::to_vec(set).expect("JSON")).expect("set");
        self.cooker.cook_changed(&[path]).expect("cycle")
    }

    pub(crate) fn published(&self) -> (LocomotionSet, Skeleton) {
        let store = AssetStore::new(self.scratch.join("store"));
        let manifest = store
            .load_manifest(&store.read_head().expect("head").expect("published"))
            .expect("manifest");
        let map = |name| {
            store
                .map(
                    &manifest
                        .resolve(name, &[Profile::Portable])
                        .expect("product")
                        .product,
                )
                .expect("map")
        };
        (
            LocomotionSet::open(map("roe/locomotion")).expect("set"),
            Skeleton::open(map("roe/skeleton")).expect("skeleton"),
        )
    }
}

/// Cook `set` and return the single refusal's reason.
pub(crate) fn refusal(set: &Value) -> String {
    let (_, report) = Kitchen::new(set);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    let (name, reason) = &report.failed[0];
    assert_eq!(name, "roe/locomotion");
    reason.clone()
}

fn cycle_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(1.0);
    d.min(1.0 - d)
}

fn find(set: &LocomotionSet, name: &str) -> usize {
    set.loops()
        .iter()
        .position(|l| l.name() == name)
        .unwrap_or_else(|| panic!("{name} in the set"))
}

#[test]
fn the_clearing_fixture_cooks_to_its_authored_strides_contacts_and_turns() {
    let (kitchen, report) = Kitchen::new(&source("assets/roe.thloco"));
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (set, skeleton) = kitchen.published();
    set.bind(&skeleton).expect("set binds the rig's skeleton");
    let authored = source("roe-authored.json");

    let idle = set.idle().expect("idle");
    assert_eq!(set.loops()[idle].role(), LoopRole::Idle);
    assert_eq!(set.travel().len(), 2, "walk and trot");
    assert_eq!(set.loops()[set.travel()[0]].name(), "walk", "slowest first");

    for (name, stride) in authored["stride"].as_object().expect("strides") {
        let l = set.loops()[find(&set, name)];
        let stride = stride.as_f64().expect("number") as f32;
        assert_eq!(l.role(), LoopRole::Travel);
        assert!(
            (l.cover - stride).abs() <= COVER_TOLERANCE * stride,
            "{name} stride {} against authored {stride}",
            l.cover
        );
        assert!(l.band_low < l.own_speed() && l.own_speed() < l.band_high);
    }
    let (walk, trot) = (set.travel()[0], set.travel()[1]);
    assert!(
        (set.loops()[walk].band_high - set.loops()[trot].band_low).abs() < 1e-6,
        "adjacent bands meet"
    );
    for (name, angle) in authored["turn_angle"].as_object().expect("turns") {
        let l = set.loops()[find(&set, name)];
        let angle = angle.as_f64().expect("number") as f32;
        let side = authored["turn_side"][name].as_f64().expect("side") as f32;
        assert_eq!(l.role(), LoopRole::Turn);
        assert!(
            (l.cover - angle).abs() <= COVER_TOLERANCE * angle,
            "{name} turn angle {} against authored {angle}",
            l.cover
        );
        assert!((l.side - side).abs() < f32::EPSILON, "{name} side");
        assert_eq!(set.turn(side), Some(find(&set, name)));
    }
    for (name, feet) in authored["contacts"].as_object().expect("contacts") {
        let index = find(&set, name);
        for (leg_index, leg) in set.legs().iter().enumerate() {
            let [start, end] = [0, 1].map(|i| feet[leg.name()][i].as_f64().expect("phase") as f32);
            let found = set.contact(index, leg_index);
            assert!(
                cycle_distance(found.start, start) <= CONTACT_TOLERANCE
                    && cycle_distance(found.end, end) <= CONTACT_TOLERANCE,
                "{name} {}: found {found:?}, authored {start}..{end}",
                leg.name()
            );
        }
    }
    for leg in 0..set.legs().len() {
        assert_eq!(
            set.contact(idle, leg).duty(),
            1.0,
            "idle stands on every foot"
        );
    }

    // The matching phase has the most of the same feet down of every phase a search tries.
    let down = |gait: usize, phase: f32| -> Vec<bool> {
        (0..set.legs().len())
            .map(|leg| set.contact(gait, leg).down(phase))
            .collect()
    };
    let same = |a: &[bool], b: &[bool]| a.iter().zip(b).filter(|(x, y)| **x && **y).count();
    for (from, to) in [(walk, trot), (trot, walk)] {
        for i in 0..MATCH_SAMPLES {
            let phase = i as f32 / MATCH_SAMPLES as f32;
            let matched = set.matching_phase(from, to, phase).expect("pair");
            let here = down(from, phase);
            let best = (0..1000)
                .map(|j| same(&here, &down(to, j as f32 / 1000.0)))
                .max()
                .expect("candidates");
            assert_eq!(
                same(&here, &down(to, matched)),
                best,
                "{} phase {phase} matched {matched}",
                set.loops()[from].name()
            );
        }
    }
}

#[test]
fn a_set_with_no_turn_on_the_spot_is_admitted() {
    let mut set = source("assets/roe.thloco");
    set["turns"] = json!([]);
    let (kitchen, report) = Kitchen::new(&set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (set, _) = kitchen.published();
    assert_eq!(set.turn(1.0), None);
    assert_eq!(set.turn(-1.0), None);
}

#[test]
fn clips_off_the_skeletons_binding_are_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    let joints = set["clips"]["trot"]["joints"]
        .as_array_mut()
        .expect("joints");
    joints.swap(3, 4);
    let reason = refusal(&set);
    assert!(
        reason.contains("clip 'trot' does not share the skeleton's binding"),
        "{reason}"
    );
    let mut set = source("assets/roe.thloco");
    for frame in set["clips"]["walk"]["poses"].as_array_mut().expect("poses") {
        frame.as_array_mut().expect("frame").pop();
    }
    let reason = refusal(&set);
    assert!(
        reason.contains("clip 'walk' does not share the skeleton's binding"),
        "{reason}"
    );
}

#[test]
fn a_gait_with_a_foot_that_never_lands_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    // Lift the hind-right leg's hoof out of reach of the ground in every trot frame.
    let hoof = set["clips"]["trot"]["joints"]
        .as_array()
        .expect("joints")
        .iter()
        .position(|j| j == "hind-1/hoof")
        .expect("hoof");
    for frame in set["clips"]["trot"]["poses"].as_array_mut().expect("poses") {
        let y = frame[hoof][0][1].as_f64().expect("y");
        frame[hoof][0][1] = json!(y + 0.2);
    }
    let reason = refusal(&set);
    assert!(
        reason.contains("gait 'trot' has foot 'hind-right' that never lands"),
        "{reason}"
    );
}

#[test]
fn a_travelling_root_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    for (i, frame) in set["clips"]["walk"]["poses"]
        .as_array_mut()
        .expect("poses")
        .iter_mut()
        .enumerate()
    {
        frame[0][0][0] = json!(0.01 * i as f64);
    }
    let reason = refusal(&set);
    assert!(
        reason.contains("clip 'walk' carries a travelling root"),
        "{reason}"
    );
}

#[test]
fn a_turn_on_the_spot_that_covers_no_heading_is_refused_by_name() {
    let mut set = source("assets/roe.thloco");
    // A turn whose frames are the idle's covers no heading.
    set["clips"]["turn-left"] = set["clips"]["idle"].clone();
    let reason = refusal(&set);
    assert!(
        reason.contains("turn 'turn-left' covers no heading"),
        "{reason}"
    );
}

#[test]
fn a_refused_replacement_leaves_the_last_good_set_in_use() {
    let good = source("assets/roe.thloco");
    let (mut kitchen, report) = Kitchen::new(&good);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (before, _) = kitchen.published();
    let mut bad = good.clone();
    bad["turns"] = json!(["idle"]);
    let report = kitchen.replace(&bad);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].1.contains("turn 'idle' covers no heading"));
    let (after, _) = kitchen.published();
    assert_eq!(after.loops().len(), before.loops().len());
    assert_eq!(
        after.turn(1.0).map(|i| after.loops()[i].name().to_owned()),
        Some("turn-left".to_owned())
    );
    let contact = |set: &LocomotionSet| -> Contact { set.contact(set.travel()[0], 0) };
    assert_eq!(contact(&after), contact(&before));
}
