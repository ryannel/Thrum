use std::fs;

use serde_json::Value;
use thrum_review::{
    CameraDescriptor, CaptureMode, FrameInput, Marker, MarkerPoint, PictureStatus, ReviewError,
    SEQUENCE_MANIFEST, Sequence, Take, TakeInput, TakeStore, compare,
};

use crate::take::{Scratch, sample_take_input};

const FLAT: CameraDescriptor = CameraDescriptor::Flat {
    centre: [0.0, 0.5],
    pixels_per_unit: 120.0,
};
const SOLID: CameraDescriptor = CameraDescriptor::Solid {
    eye: [0.0, 1.5, 6.0],
    forward: [0.0, 0.0, -1.0],
    up: [0.0, 1.0, 0.0],
    fov: 50.0,
};
const FIXED: Sequence = Sequence::Fixed { tick_hz: 60 };

/// A turn of `offsets` drawn paused, one picture each, its pixels named by `byte`.
fn paused(scratch: &Scratch, label: &str, offsets: &[u64], byte: u8) -> TakeInput {
    let mut input = sample_take_input(scratch.path(), label, true, 7, byte, 64, false);
    let (base, start) = (input.frames[0].clone(), input.start_state.tick);
    input.frames = (0_u8..)
        .zip(offsets)
        .map(|(nth, &offset)| {
            let mut frame = FrameInput {
                offset,
                older_tick: start + offset,
                newer_tick: start + offset,
                fraction: 1.0,
                camera: Some(FLAT),
                picture_png: Some(vec![byte, nth, 9]),
                ..base.clone()
            };
            frame.capture.submission = 100 + u64::from(nth);
            frame
        })
        .collect();
    input
}

fn fixed(scratch: &Scratch, label: &str, ticks: u64, byte: u8) -> TakeInput {
    TakeInput {
        sequence: FIXED,
        ..paused(scratch, label, &(0..=ticks).collect::<Vec<_>>(), byte)
    }
}

/// Six submissions of a running world, with four ticks passing in one gap.
fn realtime(scratch: &Scratch, label: &str) -> TakeInput {
    let mut input = paused(scratch, label, &[1, 1, 2, 6, 6, 7], 5);
    for (frame, (elapsed, fraction)) in input.frames.iter_mut().zip([
        (0.0, 0.25),
        (8.0, 0.75),
        (17.0, 0.25),
        (84.0, 0.25),
        (92.0, 0.75),
        (101.0, 0.25),
    ]) {
        frame.older_tick = frame.newer_tick - 1;
        frame.fraction = fraction;
        frame.elapsed_ms = Some(elapsed);
    }
    input.sequence = Sequence::Realtime {
        span_ms: 101.0,
        submitted_frames: 6,
        omitted: 4,
    };
    input
}

fn kept(store: &TakeStore, input: &TakeInput) -> Take {
    let id = store.add_take(input).expect("add take");
    store.open_take(id).expect("open take")
}

fn refused(store: &TakeStore, input: &TakeInput, why: &str) {
    match store.add_take(input) {
        Err(error @ ReviewError::SequenceRefused { mode, .. }) => {
            assert_eq!(mode, input.sequence.mode());
            assert!(error.to_string().contains(why), "{why}: {error}");
        }
        other => panic!("{why}: {other:?}"),
    }
}

#[test]
fn a_capture_mode_holds_only_the_frames_it_could_have_captured() {
    let scratch = Scratch::new("sequence-modes");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let stills = paused(&scratch, "stills", &[0, 3, 6, 12], 1);
    let turn = fixed(&scratch, "turn", 12, 2);
    let clock = realtime(&scratch, "clock");
    for (input, mode) in [
        (&stills, CaptureMode::Sampled),
        (&turn, CaptureMode::Fixed),
        (&clock, CaptureMode::Realtime),
    ] {
        let take = kept(&store, input);
        assert_eq!(take.manifest.sequence, input.sequence);
        assert_eq!(take.manifest.sequence.mode(), mode);
        let listed = store.list_takes().expect("list");
        assert_eq!(listed.last().map(|row| row.mode), Some(mode));
        for (record, frame) in take.captures.iter().zip(&input.frames) {
            assert_eq!(record.camera, frame.camera);
            assert_eq!(record.elapsed_ms, frame.elapsed_ms);
        }
    }

    // One kind is never kept under another's name.
    let as_mode = |input: &TakeInput, sequence| TakeInput {
        sequence,
        ..input.clone()
    };
    refused(&store, &as_mode(&stills, FIXED), "omits none");
    refused(&store, &as_mode(&clock, FIXED), "not paused on one tick");
    refused(
        &store,
        &as_mode(&clock, Sequence::Sampled),
        "not paused on one tick",
    );
    refused(&store, &as_mode(&turn, clock.sequence), "no elapsed");

    let edited = |input: &TakeInput, edit: &dyn Fn(&mut TakeInput)| {
        let mut input = input.clone();
        edit(&mut input);
        input
    };
    for (input, why) in [
        (
            edited(&turn, &|t| t.sequence = Sequence::Fixed { tick_hz: 0 }),
            "rate is zero",
        ),
        (edited(&turn, &|t| drop(t.frames.remove(5))), "omits none"),
        (edited(&turn, &|t| drop(t.frames.remove(0))), "omits none"),
        (edited(&turn, &|t| t.frames.clear()), "no frames"),
        (
            edited(&turn, &|t| t.frames[4].older_tick -= 1),
            "not paused",
        ),
        (edited(&turn, &|t| t.frames[4].fraction = 0.5), "not paused"),
        (
            edited(&turn, &|t| t.frames[4].elapsed_ms = Some(66.0)),
            "elapsed timestamp",
        ),
        (
            edited(&stills, &|t| t.frames[1].older_tick -= 1),
            "not paused",
        ),
        (
            edited(&stills, &|t| t.frames[1].elapsed_ms = Some(1.0)),
            "elapsed timestamp",
        ),
        (
            edited(&clock, &|t| t.frames[2].elapsed_ms = Some(7.0)),
            "goes back",
        ),
        (
            edited(&clock, &|t| t.frames[0].elapsed_ms = Some(-1.0)),
            "from the start",
        ),
        (
            edited(&clock, &|t| t.frames[0].elapsed_ms = Some(f64::NAN)),
            "from the start",
        ),
        (
            edited(&clock, &|t| t.frames[0].elapsed_ms = None),
            "no elapsed",
        ),
        (
            edited(&clock, &|t| t.frames[0].fraction = 1.01),
            "from 0 to 1",
        ),
        (
            edited(&clock, &|t| t.frames[0].fraction = -0.01),
            "from 0 to 1",
        ),
        (
            edited(&clock, &|t| drop(t.frames.pop())),
            "6 submitted frames and holds 5",
        ),
        (
            edited(&clock, &|t| {
                t.sequence = Sequence::Realtime {
                    span_ms: 100.0,
                    submitted_frames: 6,
                    omitted: 0,
                };
            }),
            "ends before its last frame",
        ),
    ] {
        refused(&store, &input, why);
    }

    let mut from_zero = turn.clone();
    from_zero.start_state.tick = 0;
    for frame in &mut from_zero.frames {
        (frame.older_tick, frame.newer_tick) = (frame.offset, frame.offset);
    }
    refused(&store, &from_zero, "committed tick 0");

    // Editing a kept take's label from one mode to another changes its identity.
    let take = kept(&store, &turn);
    let path = store.manifest_path(take.id);
    let text = fs::read_to_string(&path).expect("read manifest");
    let relabelled = text.replace(r#""mode":"fixed","tick_hz":60"#, r#""mode":"sampled""#);
    assert_ne!(text, relabelled);
    fs::write(&path, relabelled).expect("edit manifest");
    assert!(matches!(
        store.open_take(take.id),
        Err(ReviewError::TakeIdentityMismatch { .. })
    ));
}

#[test]
fn two_takes_pair_only_at_a_moment_both_drew_through_one_camera() {
    let scratch = Scratch::new("sequence-compare");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let before = kept(&store, &fixed(&scratch, "baseline", 12, 1));

    // A paused edit committed a tick, so this turn starts one tick later.
    let mut later = before.clone();
    later.start_state.tick += 1;
    for (frame, png) in later.captures.iter_mut().zip(0_u8..) {
        frame.older_tick += 1;
        frame.newer_tick += 1;
        if let Some(picture) = &mut frame.picture {
            picture.hash = thrum_asset::ContentHash::of(&[png]);
        }
    }
    let paired = compare(&before, &later, 12, 1.0);
    assert_eq!(paired.unpaired, None);
    assert_eq!(paired.pixels_changed, Some(true));
    let (a, b) = (paired.before.expect("before"), paired.after.expect("after"));
    assert_eq!((a.take, a.frame.frame_index), (before.id, 12));
    assert_eq!(a.frame.newer_tick + 1, b.frame.newer_tick);
    assert_ne!(
        a.frame.picture.map(|p| p.hash),
        b.frame.picture.map(|p| p.hash)
    );
    assert_eq!(
        compare(&before, &before, 12, 1.0).pixels_changed,
        Some(false)
    );

    let edited = |edit: &dyn Fn(&mut thrum_review::FrameRecord)| {
        let mut take = later.clone();
        edit(&mut take.captures[12]);
        take
    };
    let camera = |centre, pixels_per_unit| {
        Some(CameraDescriptor::Flat {
            centre,
            pixels_per_unit,
        })
    };
    for (take, code, named) in [
        (
            edited(&|f| f.camera = camera([2.0, 0.5], 120.0)),
            "camera-centre-differs",
            "(2, 0.5)",
        ),
        (
            edited(&|f| f.camera = camera([0.0, 0.5], 60.0)),
            "camera-scale-differs",
            "60",
        ),
        (edited(&|f| f.camera = None), "camera-missing", "after"),
        (
            edited(&|f| f.camera = Some(SOLID)),
            "camera-kind-differs",
            "3D",
        ),
        (
            edited(&|f| f.view = "map".to_owned()),
            "view-differs",
            "map",
        ),
        (
            edited(&|f| f.extent = [640, 360]),
            "extent-differs",
            "640 × 360",
        ),
        (
            edited(&|f| f.older_tick -= 1),
            "older-tick-differs",
            "blend",
        ),
        (edited(&|f| f.fraction = 0.5), "missing-frame", "after"),
    ] {
        let found = compare(&before, &take, 12, 1.0);
        let why = found.unpaired.expect("unpaired");
        assert_eq!(why.code(), code);
        assert!(why.to_string().contains(named), "{named}: {why}");
        assert_eq!(found.pixels_changed, None);
        // The rest of the turn is untouched and still pairs.
        assert_eq!(compare(&before, &take, 11, 1.0).unpaired, None);
    }
    // A 3D scene pairs the same way, by where its camera is and what it shows.
    let through = |take: &Take, camera| {
        let mut take = take.clone();
        take.captures[12].camera = Some(camera);
        take
    };
    let CameraDescriptor::Solid {
        eye, forward, up, ..
    } = SOLID
    else {
        unreachable!("a 3D camera");
    };
    let solid = through(&before, SOLID);
    let with = |eye, forward, up, fov| {
        let after = through(
            &later,
            CameraDescriptor::Solid {
                eye,
                forward,
                up,
                fov,
            },
        );
        let why = compare(&solid, &after, 12, 1.0).unpaired?;
        Some((why.code(), why.to_string()))
    };
    assert_eq!(with(eye, forward, up, 50.0), None);
    for (found, code, named) in [
        (
            with([0.0, 2.5, 6.0], forward, up, 50.0),
            "camera-place-differs",
            "(0, 2.5, 6)",
        ),
        (
            with(eye, [0.6, 0.0, -0.8], up, 50.0),
            "camera-direction-differs",
            "(0.6, 0, -0.8)",
        ),
        (
            with(eye, forward, [1.0, 0.0, 0.0], 50.0),
            "camera-direction-differs",
            "(1, 0, 0)",
        ),
        (
            with(eye, forward, up, 60.0),
            "camera-fov-differs",
            "50 degrees before, 60",
        ),
    ] {
        let (found, told) = found.expect("unpaired");
        assert_eq!(found, code);
        assert!(told.contains(named), "{told}");
    }
    let past = compare(&before, &later, 13, 1.0);
    assert_eq!(past.unpaired.expect("past the end").code(), "missing-frame");
    assert!(past.before.is_none() && past.after.is_none());

    // The same tick submitted twice pairs through the submission whose extent matches.
    let mut twice = later.clone();
    let mut resized = twice.captures[12].clone();
    resized.extent = [640, 360];
    twice.captures.insert(12, resized);
    let found = compare(&before, &twice, 12, 1.0);
    assert_eq!(found.unpaired, None);
    assert_eq!(found.after.expect("after").frame.extent, [960, 540]);
}

#[test]
fn scrubbing_holds_real_gaps_and_every_frame_gives_its_marker_and_restore_plan() {
    let scratch = Scratch::new("sequence-scrub");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");

    let turn = kept(&store, &fixed(&scratch, "turn", 12, 2));
    let start = turn.start_state.tick;
    let line = turn.manifest.sequence.timeline(start, &turn.captures);
    assert!(line.plays);
    for (nth, place) in line.at.iter().enumerate() {
        assert_eq!(line.frame_at(*place), Some(nth));
        assert_eq!(line.frame_at(place + 16.0), Some(nth));
        assert_eq!(line.frame_at(place + 16.7), Some((nth + 1).min(12)));
    }

    let clock = kept(&store, &realtime(&scratch, "clock"));
    let line = clock.manifest.sequence.timeline(start, &clock.captures);
    assert!(line.plays);
    assert_eq!(line.at, [0.0, 8.0, 17.0, 84.0, 92.0, 101.0]);
    let shown = [0.0, 16.9, 17.0, 50.0, 83.9, 84.0, 500.0].map(|at| line.frame_at(at));
    assert_eq!(shown, [0, 1, 2, 2, 2, 3, 5].map(Some));
    let plan = clock.captures[3].restore_plan();
    assert_eq!(
        (plan.tick, plan.exact_fraction, plan.fraction),
        (start + 6, false, 0.25)
    );
    assert_eq!((plan.older_tick, plan.newer_tick), (start + 5, start + 6));

    // Stills only step. Two submissions of one paused tick stay two frames with two markers.
    let mut twice = paused(&scratch, "twice", &[0, 12, 12], 3);
    twice.frames[2].extent = [640, 360];
    let stills = kept(&store, &twice);
    let line = stills.manifest.sequence.timeline(start, &stills.captures);
    assert!(!line.plays);
    assert_eq!(line.at, [0.0, 12.0, 12.0]);

    // Lose a picture. Its frame can still be marked, found and restored.
    let lost = stills.captures[2].picture.clone().expect("picture").hash;
    fs::remove_file(store.picture_path(lost)).expect("remove picture");
    let stills = store.open_take(stills.id).expect("reopen");
    let mut texts = Vec::new();
    for take in [&turn, &clock, &stills] {
        for frame in &take.captures {
            for point in [None, Some(MarkerPoint::new(0.25, 0.5).expect("point"))] {
                let marker = Marker::for_frame(take, frame.frame_index, point).expect("mark");
                let text = marker.to_string();
                let found = store
                    .resolve(&text.parse().expect("read marker"))
                    .expect("resolve");
                assert_eq!(found.frame, *frame);
                assert_eq!(found.point.is_some(), point.is_some());
                assert_eq!(found.frame.restore_plan().tick, frame.newer_tick);
                texts.push(text);
            }
        }
    }
    assert!(turn.captures[12].restore_plan().exact_fraction);
    let count = texts.len();
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), count);
    let gone = Marker::for_frame(&stills, 2, None).expect("mark");
    assert!(matches!(
        store.resolve(&gone).expect("resolve").picture,
        PictureStatus::Unavailable { .. }
    ));
}

/// Read a stored archive the way an unzip tool does, from its directory at the end.
fn unzip(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let short = |at: usize| usize::from(u16::from_le_bytes([archive[at], archive[at + 1]]));
    let long = |at: usize| short(at) + (short(at + 2) << 16);
    let end = archive.len() - 22;
    assert_eq!(&archive[end..end + 4], b"PK\x05\x06");
    let mut at = long(end + 16);
    let files = (0..short(end + 10))
        .map(|_| {
            assert_eq!(&archive[at..at + 4], b"PK\x01\x02");
            assert_eq!(short(at + 10), 0, "stored");
            let (size, name, local) = (long(at + 24), short(at + 28), long(at + 42));
            assert_eq!(&archive[local..local + 4], b"PK\x03\x04");
            assert_eq!(archive[local + 4..local + 30], archive[at + 6..at + 32]);
            let text = String::from_utf8(archive[at + 46..at + 46 + name].to_vec()).expect("name");
            assert_eq!(&archive[local + 30..local + 30 + name], text.as_bytes());
            let data = local + 30 + name;
            at += 46 + name;
            (text, archive[data..data + size].to_vec())
        })
        .collect();
    assert_eq!(at, end);
    files
}

#[test]
fn a_download_holds_every_kept_picture_in_order_and_says_which_is_gone() {
    let scratch = Scratch::new("sequence-archive");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let input = realtime(&scratch, "clock");
    let take = kept(&store, &input);
    let lost = take.captures[2].picture.clone().expect("picture").hash;
    fs::remove_file(store.picture_path(lost)).expect("remove picture");
    let take = store.open_take(take.id).expect("reopen");

    let archive = store.sequence_archive(&take).expect("pack");
    let files = unzip(&archive);
    assert_eq!(files[0].0, SEQUENCE_MANIFEST);
    let pictures = [0, 1, 3, 4, 5].map(|nth: usize| {
        (
            format!("frames/{nth:04}.png"),
            input.frames[nth].picture_png.clone().expect("png"),
        )
    });
    assert_eq!(files[1..], pictures);
    // The check value every CRC-32 is known by, through the archive's own field.
    let known = {
        let mut input = paused(&scratch, "crc", &[0], 1);
        input.frames[0].picture_png = Some(b"123456789".to_vec());
        let archive = store.sequence_archive(&kept(&store, &input)).expect("pack");
        let name = b"frames/0000.png";
        let at = archive
            .windows(name.len())
            .rposition(|part| part == name)
            .expect("directory entry")
            - 46;
        u32::from_le_bytes(archive[at + 16..at + 20].try_into().expect("crc"))
    };
    assert_eq!(known, 0xcbf4_3926);

    let manifest: Value = serde_json::from_slice(&files[0].1).expect("manifest");
    assert_eq!(manifest["take"], take.id.to_hex());
    assert_eq!(manifest["sequence"]["mode"], "realtime");
    assert_eq!(manifest["sequence"]["span_ms"], 101.0);
    assert_eq!(manifest["sequence"]["omitted"], 4);
    let frames = manifest["frames"].as_array().expect("frames");
    assert_eq!(frames.len(), 6);
    for (nth, (row, record)) in frames.iter().zip(&take.captures).enumerate() {
        assert_eq!(row["frame_index"], nth);
        assert_eq!(row["capture"]["submission"], record.capture.submission);
        assert_eq!(row["elapsed_ms"].as_f64(), record.elapsed_ms);
        assert_eq!(row["fraction"].as_f64(), Some(record.fraction));
        assert_eq!(row["camera"]["pixels_per_unit"], 120.0);
        assert_eq!(row["extent"][0], 960);
        let hash = record.picture.as_ref().expect("picture").hash.to_hex();
        assert_eq!(row["picture"]["hash"], hash);
        if nth == 2 {
            assert_eq!(row["picture"]["status"], "unavailable");
            assert_eq!(row["picture"]["file"], Value::Null);
        } else {
            assert_eq!(row["picture"]["status"], "available");
            assert_eq!(row["picture"]["file"], format!("frames/{nth:04}.png"));
        }
    }
}
