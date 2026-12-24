mod fixture_rules;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::json;
use thrum::prelude::*;
use thrum_asset::{ContentHash, Head};
use thrum_core::sim::RuleSetIdentity;
use thrum_review::{
    BuildIdentity, CaptureRef, ContentIdentity, FrameInput, PartKind, PictureStatus, ReviewError,
    Sequence, StartState, StartStateKind, Take, TakeEvent, TakeId, TakeInput, TakeReading,
    TakeStore,
};

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Self {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("thrum-review-{name}-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create scratch dir");
        Self(dir)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

fn fixture_recording_and_save(scratch: &Path, steps: u32) -> (Vec<u8>, Vec<u8>, u64, u64) {
    const RULES_HEX: &str = "4242424242424242424242424242424242424242424242424242424242424242";
    let mut game = Game::new("review-fixture")
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::take::fixture_rules",
            Some(RULES_HEX),
            None,
            (None, None, "it", None),
        ))
        .saved::<fixture_rules::Counter>(Slot::new("slot"))
        .scene(|scene: &mut Scene| {
            scene.rules(fixture_rules::advance);
        })
        .test()
        .expect("start fixture game");
    game.step().expect("step to start tick");
    let start_tick = game.committed_tick();
    let start_digest = game.digest();
    let save_bytes = game
        .save_bytes(Slot::new("slot"))
        .expect("read save bytes")
        .unwrap_or_else(|| {
            game.save::<fixture_rules::Counter>().expect("save counter");
            game.save_bytes(Slot::new("slot"))
                .expect("read save bytes after save")
                .expect("saved bytes present")
        });

    game.start_recording().expect("start recording");
    for _ in 0..steps {
        game.step().expect("step recorded tick");
    }
    let recording = game.finish_recording().expect("finish recording");
    let rec_path = scratch.join(format!("fixture-{steps}.thrum-rec"));
    recording.write(&rec_path).expect("write recording");
    let rec_bytes = fs::read(&rec_path).expect("read recording bytes");
    (rec_bytes, save_bytes, start_tick, start_digest)
}

pub(crate) fn sample_take_input(
    scratch: &Path,
    label: &str,
    pinned: bool,
    seed: u64,
    payload_byte: u8,
    payload_len: usize,
    with_events_and_readings: bool,
) -> TakeInput {
    let (recording_bytes, save_bytes, start_tick, start_digest) =
        fixture_recording_and_save(scratch, 4);
    let head = Head {
        epoch: 3,
        generation: 7,
        manifest: ContentHash::of(&[payload_byte; 16]),
    };
    let content = Some(ContentIdentity::from_head(head));
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.resize(payload_len.max(64), payload_byte);

    let events = if with_events_and_readings {
        vec![TakeEvent {
            tick: Some(start_tick + 1),
            kind: "entity".to_owned(),
            payload: json!({"entity": "1", "changed": true}),
        }]
    } else {
        Vec::new()
    };
    let readings = if with_events_and_readings {
        vec![TakeReading {
            offset: 2,
            tick: start_tick + 2,
            query: json!({"resource": "Counter", "field": ["steps"]}),
            value: json!({"steps": 3}),
        }]
    } else {
        Vec::new()
    };

    TakeInput {
        label: Some(label.to_owned()),
        pinned,
        build: BuildIdentity {
            build_id: format!("build-{label}"),
            tool_version: "0.1.0".to_owned(),
        },
        rule_set: RuleSetIdentity([0x42; 32]),
        content,
        settings: json!({"controls": [{"key": "gain", "value": 1.0, "owner": "shared"}]}),
        start_state: StartState {
            kind: StartStateKind::SdkSave,
            tick: start_tick,
            digest: start_digest,
            bytes: save_bytes,
        },
        seed,
        recording_bytes,
        events,
        readings,
        sequence: Sequence::Sampled,
        frames: vec![FrameInput {
            offset: 0,
            capture: CaptureRef {
                session: 11,
                submission: 27,
                device_generation: 1,
                world_epoch: "1".to_owned(),
                timeline: 3,
            },
            older_tick: start_tick,
            newer_tick: start_tick,
            fraction: 1.0,
            drawn_publication: content,
            view: "main".to_owned(),
            extent: [960, 540],
            camera: None,
            elapsed_ms: None,
            picture_png: Some(png),
        }],
        source: BTreeMap::new(),
    }
}

fn assert_take_matches_input(take: &Take, input: &TakeInput) {
    assert_eq!(take.label, input.label);
    assert_eq!(take.pinned, input.pinned);
    assert_eq!(take.build, input.build);
    assert_eq!(take.rule_set, input.rule_set);
    assert_eq!(take.content, input.content);
    assert_eq!(take.settings, input.settings);
    assert_eq!(take.start_state, input.start_state);
    assert_eq!(take.seed, input.seed);
    assert_eq!(take.recording_bytes, input.recording_bytes);
    assert_eq!(take.events, input.events);
    assert_eq!(take.readings, input.readings);
    assert_eq!(take.captures.len(), input.frames.len());
    for (record, frame) in take.captures.iter().zip(&input.frames) {
        assert_eq!(record.offset, frame.offset);
        assert_eq!(record.capture, frame.capture);
        assert_eq!(record.older_tick, frame.older_tick);
        assert_eq!(record.newer_tick, frame.newer_tick);
        assert_eq!(record.fraction, frame.fraction);
        assert_eq!(record.drawn_publication, frame.drawn_publication);
        assert_eq!(record.view, frame.view);
        assert_eq!(record.extent, frame.extent);
    }
}

#[test]
fn reopen_child_process() {
    let Ok(store_dir) = std::env::var("THRUM_REVIEW_VERIFY_STORE") else {
        return;
    };
    let id_hex = std::env::var("THRUM_REVIEW_VERIFY_TAKE").expect("take id env");
    let expected_path = std::env::var("THRUM_REVIEW_VERIFY_EXPECTED").expect("expected file env");

    let store = TakeStore::open(&store_dir).expect("reopen store in child process");
    let id = TakeId::from_hex(&id_hex).expect("parse take id");
    let take = store.open_take(id).expect("open take in child process");
    let recording = store
        .open_recording(&take)
        .expect("open SDK recording through public interface");
    assert!(recording.digests().count() >= 5);

    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(expected_path).expect("read expected"))
            .expect("parse expected");
    let actual = json!({
        "build": take.build,
        "rule_set": format!("{:?}", take.rule_set),
        "content": take.content,
        "settings": take.settings,
        "start_kind": take.start_state.kind,
        "start_tick": take.start_state.tick,
        "start_digest": take.start_state.digest,
        "start_bytes_hash": ContentHash::of(&take.start_state.bytes).to_hex(),
        "seed": take.seed,
        "recording_hash": ContentHash::of(&take.recording_bytes).to_hex(),
        "events": take.events,
        "readings": take.readings,
        "captures": take.captures,
        "picture_statuses": take.picture_statuses,
    });
    assert_eq!(actual, expected);
}

// WP1.1 (1): Populated take reopened by another process matches every part, and repeating with
// empty events and readings preserves both empty collections.
#[test]
fn populated_and_empty_take_round_trip_across_processes() {
    let scratch = Scratch::new("roundtrip");
    let store_dir = scratch.path().join("store");
    let store = TakeStore::open(&store_dir).expect("open store");

    for (label, populated) in [("populated", true), ("empty-collections", false)] {
        let input = sample_take_input(
            scratch.path(),
            label,
            true,
            12345,
            if populated { 0x11 } else { 0x22 },
            512,
            populated,
        );
        let id = store.add_take(&input).expect("add take");
        let reopened = store.open_take(id).expect("reopen take in same process");
        assert_take_matches_input(&reopened, &input);
        if populated {
            assert_eq!(reopened.events.len(), 1);
            assert_eq!(reopened.readings.len(), 1);
        } else {
            assert_eq!(reopened.events.len(), 0);
            assert_eq!(reopened.readings.len(), 0);
        }

        let expected = json!({
            "build": reopened.build,
            "rule_set": format!("{:?}", reopened.rule_set),
            "content": reopened.content,
            "settings": reopened.settings,
            "start_kind": reopened.start_state.kind,
            "start_tick": reopened.start_state.tick,
            "start_digest": reopened.start_state.digest,
            "start_bytes_hash": ContentHash::of(&reopened.start_state.bytes).to_hex(),
            "seed": reopened.seed,
            "recording_hash": ContentHash::of(&reopened.recording_bytes).to_hex(),
            "events": reopened.events,
            "readings": reopened.readings,
            "captures": reopened.captures,
            "picture_statuses": reopened.picture_statuses,
        });
        let expected_path = scratch.path().join(format!("expected-{label}.json"));
        fs::write(
            &expected_path,
            serde_json::to_vec(&expected).expect("serialize expected"),
        )
        .expect("write expected");

        let exe = std::env::current_exe().expect("current test binary");
        let output = Command::new(exe)
            .args(["--exact", "take::reopen_child_process", "--nocapture"])
            .env("THRUM_REVIEW_VERIFY_STORE", &store_dir)
            .env("THRUM_REVIEW_VERIFY_TAKE", id.to_hex())
            .env("THRUM_REVIEW_VERIFY_EXPECTED", &expected_path)
            .output()
            .expect("spawn child process");
        assert!(
            output.status.success(),
            "child process verification failed for {label}:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

// WP1.1 (2): Changing one byte in each part in turn names and refuses that part. Editing the
// manifest to match the change fails the take identity check.
#[test]
fn corrupt_part_and_edited_manifest_are_refused() {
    let scratch = Scratch::new("corrupt");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let input = sample_take_input(scratch.path(), "integrity", true, 99, 0x33, 512, true);
    let id = store.add_take(&input).expect("add take");
    let take = store.open_take(id).expect("open clean take");

    for kind in PartKind::ALL {
        let hex = take
            .manifest
            .parts
            .get(kind.as_str())
            .expect("part hash in manifest");
        let hash = ContentHash::from_hex(hex).expect("valid part hash");
        let path = store.object_path(hash);
        let original = fs::read(&path).expect("read original part");
        assert!(!original.is_empty(), "part {} is empty", kind.as_str());

        let mut mutated = original.clone();
        mutated[0] ^= 0x01;
        fs::write(&path, &mutated).expect("write mutated part");

        let err = store
            .open_take(id)
            .expect_err("mutated part must be refused");
        match err {
            ReviewError::CorruptPart { part, .. } => {
                assert_eq!(part, kind.as_str(), "error must name the corrupted part");
            }
            other => panic!("expected CorruptPart for {}, got {other:?}", kind.as_str()),
        }

        // Restore before moving to the next part.
        fs::write(&path, &original).expect("restore part");
    }

    // Also mutate one byte of the picture blob and verify it names the picture part.
    let pic_hash = take.captures[0].picture.as_ref().expect("picture ref").hash;
    let pic_path = store.picture_path(pic_hash);
    let orig_pic = fs::read(&pic_path).expect("read original picture");
    let mut bad_pic = orig_pic.clone();
    bad_pic[0] ^= 0x01;
    fs::write(&pic_path, &bad_pic).expect("write mutated picture");
    let err = store
        .open_take(id)
        .expect_err("mutated picture must be refused");
    match err {
        ReviewError::CorruptPart { part, .. } => assert_eq!(part, "picture[0]"),
        other => panic!("expected CorruptPart for picture[0], got {other:?}"),
    }
    fs::write(&pic_path, &orig_pic).expect("restore picture");

    // Edit the seed part AND update the manifest on disk to match the new hash; opening under the
    // original take identity must fail the take identity check.
    let mut edited_manifest = take.manifest.clone();
    let new_seed_bytes = serde_json::to_vec(&777u64).expect("serialize new seed");
    let new_seed_hash = ContentHash::of(&new_seed_bytes);
    fs::write(store.object_path(new_seed_hash), &new_seed_bytes).expect("write new seed");
    edited_manifest
        .parts
        .insert(PartKind::Seed.as_str().to_owned(), new_seed_hash.to_hex());
    let edited_manifest_bytes =
        serde_json::to_vec(&edited_manifest).expect("serialize edited manifest");
    fs::write(store.manifest_path(id), &edited_manifest_bytes).expect("overwrite manifest");

    let err = store
        .open_take(id)
        .expect_err("edited manifest must fail take identity check");
    assert!(
        matches!(err, ReviewError::TakeIdentityMismatch { expected, .. } if expected == id),
        "expected TakeIdentityMismatch, got {err:?}"
    );
}

// WP1.1 (3): Pinned A and B outlive budget; unpinned C expires when unpinned D arrives; separately,
// adding pinned C over budget is refused for budget; A and B stay pinned and verify after every op.
#[test]
fn pinned_takes_outlive_budget_and_overbudget_pin_is_refused() {
    let scratch = Scratch::new("budget");

    let make = |label: &str, pinned: bool, seed: u64, byte: u8| {
        sample_take_input(scratch.path(), label, pinned, seed, byte, 4096, true)
    };

    // Case 3a: Expiry of unpinned C when unpinned D is added.
    let mut store = TakeStore::open(scratch.path().join("store-expiry")).expect("open store");
    let a_in = make("A", true, 1, 0xA1);
    let b_in = make("B", true, 2, 0xB2);
    let c_in = make("C", false, 3, 0xC3);
    let d_in = make("D", false, 4, 0xD4);

    let a_id = store.add_take(&a_in).expect("pin A");
    let b_id = store.add_take(&b_in).expect("pin B");
    let bytes_ab = store.stored_bytes().expect("measure A+B");
    let bytes_abc = store.measure_with(&c_in).expect("measure A+B+C");
    let bytes_abd = store.measure_with(&d_in).expect("measure A+B+D");

    // Measure A+B+C+D in a scratch copy to be sure our budget sits strictly below A+B+C+D.
    let probe = TakeStore::open(scratch.path().join("probe")).expect("open probe");
    probe.add_take(&a_in).expect("probe A");
    probe.add_take(&b_in).expect("probe B");
    probe.add_take(&c_in).expect("probe C");
    let bytes_abcd = probe.measure_with(&d_in).expect("measure A+B+C+D");

    let limit = bytes_abc.max(bytes_abd);
    assert!(
        bytes_ab < limit && limit < bytes_abcd,
        "expected A+B ({bytes_ab}) < limit ({limit}) < A+B+C+D ({bytes_abcd})"
    );
    store.set_budget(limit).expect("set expiry budget");

    let c_id = store.add_take(&c_in).expect("add unpinned C");
    assert_take_matches_input(&store.open_take(c_id).expect("reopen C"), &c_in);
    assert!(store.open_take(a_id).expect("verify A after C").pinned);
    assert!(store.open_take(b_id).expect("verify B after C").pinned);

    let d_id = store.add_take(&d_in).expect("add unpinned D");
    assert!(
        matches!(store.open_take(c_id), Err(ReviewError::TakeNotFound(_))),
        "unpinned C must have expired when D was added"
    );
    assert_take_matches_input(&store.open_take(d_id).expect("reopen D"), &d_in);
    assert!(
        store.stored_bytes().expect("stored bytes after D") <= limit,
        "store must fit within budget after expiring C"
    );
    assert!(store.open_take(a_id).expect("verify A after D").pinned);
    assert!(store.open_take(b_id).expect("verify B after D").pinned);

    // Case 3b: Over-budget pin is refused without disturbing pinned A and B.
    let mut pin_store = TakeStore::open(scratch.path().join("store-pin")).expect("open pin store");
    let a2 = pin_store.add_take(&a_in).expect("pin A2");
    let b2 = pin_store.add_take(&b_in).expect("pin B2");
    let c_pinned = make("C-pin", true, 5, 0xC5);
    let pinned_ab = pin_store.stored_bytes().expect("measure pinned A+B");
    let pinned_abc = pin_store
        .measure_with(&c_pinned)
        .expect("measure pinned A+B+C");
    assert!(pinned_ab < pinned_abc);
    pin_store.set_budget(pinned_ab).expect("set pin budget");

    let err = pin_store
        .add_take(&c_pinned)
        .expect_err("over-budget pinned C must be refused");
    assert!(
        matches!(err, ReviewError::BudgetExceeded { .. }),
        "expected BudgetExceeded, got {err:?}"
    );
    assert!(pin_store.open_take(a2).expect("verify A2").pinned);
    assert!(pin_store.open_take(b2).expect("verify B2").pinned);
}

/// A recording that begins before the turn, and the world image taken where the turn starts.
fn mid_recording_start(scratch: &Path) -> (Vec<u8>, StartState) {
    const RULES_HEX: &str = "4242424242424242424242424242424242424242424242424242424242424242";
    let mut game = Game::new("review-image")
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::take::fixture_rules",
            Some(RULES_HEX),
            None,
            (None, None, "it", None),
        ))
        .saved::<fixture_rules::Counter>(Slot::new("slot"))
        .scene(|scene: &mut Scene| {
            scene.rules(fixture_rules::advance);
        })
        .test()
        .expect("start fixture game");
    game.start_recording().expect("start recording");
    game.step_ticks(3).expect("approach");
    let start = StartState {
        kind: StartStateKind::WorldImage,
        tick: game.committed_tick(),
        digest: game.digest(),
        bytes: game
            .__take_reload_handoff()
            .expect("world image")
            .into_bytes(),
    };
    game.step_ticks(4).expect("turn");
    let path = scratch.join("mid.thrum-rec");
    game.finish_recording()
        .expect("recording")
        .write(&path)
        .expect("write recording");
    (fs::read(&path).expect("read recording"), start)
}

#[test]
fn a_take_replays_from_its_start_and_a_start_that_cannot_replay_is_refused() {
    let scratch = Scratch::new("start");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let (recording_bytes, start) = mid_recording_start(scratch.path());
    let mut input = sample_take_input(scratch.path(), "start", true, 0, 0x21, 256, false);
    input.recording_bytes = recording_bytes;
    input.start_state = start.clone();

    let take = store
        .open_take(store.add_take(&input).expect("add take"))
        .expect("open take");
    let whole = store.open_recording(&take).expect("whole recording");
    let turn = store.replay_recording(&take).expect("turn from its start");
    assert!(turn.starts_from_image());
    assert_eq!(
        turn.digests().collect::<Vec<_>>(),
        whole
            .digests()
            .filter(|(tick, _)| *tick >= start.tick)
            .collect::<Vec<_>>()
    );
    assert_eq!(turn.digests().count(), 5);

    let refused = |bytes: Vec<u8>, tick: u64, digest: u64| {
        let mut bad = input.clone();
        bad.start_state = StartState {
            kind: StartStateKind::WorldImage,
            tick,
            digest,
            bytes,
        };
        store
            .add_take(&bad)
            .expect_err("unusable start")
            .to_string()
    };
    assert!(refused(Vec::new(), start.tick, start.digest).contains("empty"));
    refused(b"{}".to_vec(), start.tick, start.digest);
    refused(start.bytes.clone(), start.tick, start.digest ^ 1);
    let (next, digest) = whole.digests().nth(4).expect("a later tick");
    refused(start.bytes.clone(), next, digest);
    let mut other_rules = input.clone();
    other_rules.rule_set = RuleSetIdentity([7; 32]);
    store.add_take(&other_rules).expect_err("other rules");
    assert_eq!(store.list_takes().expect("list").len(), 1);
}

#[test]
fn sessions_adding_at_once_keep_every_take_and_a_damaged_part_is_written_back() {
    let scratch = Scratch::new("sessions");
    let root = scratch.path().join("store");
    let inputs: Vec<_> = (0..8_u8)
        .map(|n| {
            sample_take_input(
                scratch.path(),
                &format!("s{n}"),
                true,
                n.into(),
                n,
                128,
                true,
            )
        })
        .collect();
    std::thread::scope(|scope| {
        for input in &inputs {
            let root = &root;
            scope.spawn(move || {
                let store = TakeStore::open(root).expect("open store");
                store.add_take(input).expect("pin take");
            });
        }
    });
    let store = TakeStore::open(&root).expect("reopen store");
    let takes = store.list_takes().expect("list takes");
    assert_eq!(takes.len(), inputs.len());
    for take in &takes {
        store.open_take(take.id).expect("every pinned take opens");
    }

    let id = store.add_take(&inputs[0]).expect("same take");
    let seed = &store.open_take(id).expect("open").manifest.parts["seed"];
    let path = store.object_path(ContentHash::from_hex(seed).expect("hash"));
    fs::write(&path, b"9").expect("damage the seed");
    store.open_take(id).expect_err("damaged part");
    assert_eq!(store.add_take(&inputs[0]).expect("record it again"), id);
    store.open_take(id).expect("part written back");
    assert_eq!(store.list_takes().expect("list").len(), inputs.len());
}

#[test]
fn a_take_keeps_the_games_files_once_and_gives_each_back() {
    let scratch = Scratch::new("source");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let bare = sample_take_input(scratch.path(), "bare", true, 1, 1, 128, true);
    let without = store.add_take(&bare).expect("a take without files");
    let empty = store.stored_bytes().expect("bytes");
    let art = vec![7_u8; 5000];
    let take = |label: &str, rules: &str| {
        let mut input = sample_take_input(scratch.path(), label, true, 1, 1, 128, true);
        input.source = BTreeMap::from([
            ("assets/hero.png".to_owned(), art.clone()),
            ("assets/hero-again.png".to_owned(), art.clone()),
            ("src/rules.rs".to_owned(), rules.as_bytes().to_vec()),
        ]);
        input
    };
    let (before, after) = (take("before", "jump(2)"), take("after", "jump(3)"));
    let first = store.add_take(&before).expect("a take with files");
    let one = store.stored_bytes().expect("bytes") - empty;
    assert!(
        one > 5000 && one < 8000,
        "{one} bytes for one picture and one rule"
    );
    let second = store.add_take(&after).expect("another edition");
    let two = store.stored_bytes().expect("bytes") - empty - one;
    assert!(two < 3000, "{two} more bytes for one changed rule");

    for (id, input) in [(first, &before), (second, &after)] {
        let take = store.open_take(id).expect("open");
        assert_eq!(store.read_source(&take).expect("its files"), input.source);
    }
    let bare = store.open_take(without).expect("open");
    assert!(store.read_source(&bare).expect("no files").is_empty());

    let take = store.open_take(second).expect("open");
    let rules = ContentHash::from_hex(&take.manifest.source["src/rules.rs"]).expect("hash");
    fs::write(store.object_path(rules), "jump(9)").expect("damage a file");
    let refused = store
        .read_source(&take)
        .expect_err("a damaged file")
        .to_string();
    assert!(refused.contains("src/rules.rs"), "{refused}");
}

// WP1.1 (4): Removing a picture leaves its take readable with that reference unavailable.
#[test]
fn removing_picture_leaves_take_readable_with_unavailable_reference() {
    let scratch = Scratch::new("missing-pic");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let input = sample_take_input(scratch.path(), "pic-removed", true, 7, 0x77, 256, true);
    let id = store.add_take(&input).expect("add take");
    let before = store.open_take(id).expect("open take before removal");
    let pic_ref = before.captures[0]
        .picture
        .as_ref()
        .expect("picture ref")
        .clone();
    assert!(matches!(
        before.picture_statuses[0],
        PictureStatus::Available { .. }
    ));

    fs::remove_file(store.picture_path(pic_ref.hash)).expect("remove picture file");

    let after = store.open_take(id).expect("take must stay readable");
    assert_take_matches_input(&after, &input);
    assert_eq!(
        after.picture_statuses[0],
        PictureStatus::Unavailable { reference: pic_ref }
    );
}

// WP1.1 (5): Opening a foreign take is refused with both project identities.
#[test]
fn opening_foreign_take_refuses_with_both_project_identities() {
    let scratch = Scratch::new("foreign");
    let store_a = TakeStore::open(scratch.path().join("project-a")).expect("open project A");
    let store_b = TakeStore::open(scratch.path().join("project-b")).expect("open project B");
    assert_ne!(store_a.project_id(), store_b.project_id());

    let input = sample_take_input(scratch.path(), "from-a", true, 42, 0x55, 256, true);
    let id = store_a.add_take(&input).expect("add take to project A");

    // Copy manifest into project B's store to simulate opening a foreign take.
    fs::copy(store_a.manifest_path(id), store_b.manifest_path(id)).expect("copy manifest");

    let err = store_b
        .open_take(id)
        .expect_err("foreign take must be refused");
    match err {
        ReviewError::ForeignProject { expected, actual } => {
            assert_eq!(&expected, store_b.project_id());
            assert_eq!(&actual, store_a.project_id());
        }
        other => panic!("expected ForeignProject, got {other:?}"),
    }
}
