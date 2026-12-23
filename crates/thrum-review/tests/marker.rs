use std::fs;

use thrum_review::{
    MAX_MARKER_LEN, Marker, MarkerPoint, PictureStatus, ReviewError, Sequence, Take, TakeId,
    TakeStore,
};

use crate::take::{Scratch, sample_take_input};

/// A take whose two frames were both submitted while paused at tick 12, before and after a resize.
fn paused_across_a_resize(store: &TakeStore, scratch: &Scratch) -> Take {
    let mut input = sample_take_input(scratch.path(), "resized", true, 7, 1, 256, true);
    let mut before = input.frames[0].clone();
    (before.older_tick, before.newer_tick, before.fraction) = (12, 12, 1.0);
    before.extent = [1280, 720];
    before.capture.submission = 40;
    let mut after = before.clone();
    after.extent = [900, 1600];
    after.capture.submission = 41;
    after.picture_png = Some(vec![2; 128]);
    input.frames = vec![before, after];
    let id = store.add_take(&input).expect("add take");
    store.open_take(id).expect("open take")
}

fn assert_plain(text: &str) {
    assert!(text.len() <= MAX_MARKER_LEN, "{} characters", text.len());
    assert!(text.bytes().all(|b| b.is_ascii_graphic()), "{text}");
}

#[test]
fn a_marker_is_one_short_line_that_gives_nothing_private_away() {
    let scratch = Scratch::new("folder-of-morwenna");
    let store = TakeStore::open_project(scratch.path()).expect("open project");
    let mut input = sample_take_input(scratch.path(), "label-quokka", true, 7, 1, 256, true);
    input.build.build_id = "host-zanzibar.local".to_owned();
    input.settings = serde_json::json!({"token": "sk-hunter2", "user": "user-morwenna"});
    // The longest frame record a store is asked to hold: a year at 120 Hz, between two ticks.
    input.frames[0].view = "view-of-xanthe".to_owned();
    input.frames[0].newer_tick = 3_784_320_000;
    input.frames[0].older_tick = 3_784_319_999;
    input.frames[0].fraction = 0.053_333_333_333_333_34;
    input.frames[0].offset = 3_784_320_000 - input.start_state.tick;
    input.frames[0].elapsed_ms = Some(0.0);
    input.sequence = Sequence::Realtime {
        span_ms: 0.0,
        submitted_frames: 1,
        omitted: 0,
    };
    let id = store.add_take(&input).expect("add take");
    let take = store.open_take(id).expect("open take");
    let point = MarkerPoint::new(0.123_45, 0.987_65).expect("point");
    for point in [None, Some(point)] {
        let marker = Marker::for_frame(&take, 0, point).expect("mark");
        let text = marker.to_string();
        assert_plain(&text);
        for private in [
            "quokka", "zanzibar", "local", "hunter2", "morwenna", "xanthe", "/", "\\", "@",
        ] {
            assert!(!text.contains(private), "{private} in {text}");
        }
        let resolved = store.resolve(&text.parse().expect("read")).expect("find");
        assert_eq!(resolved.frame, take.captures[0]);
    }
}

#[test]
fn markers_round_trip_and_other_text_is_refused_by_name() {
    let scratch = Scratch::new("marker-round-trip");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let take = TakeId::of_manifest(b"a take");
    let whole = Marker {
        project: store.project_id().clone(),
        take,
        frame_index: 3,
        tick: 12,
        fraction: 1.0,
        point: None,
    };
    let point = |x, y| Some(MarkerPoint::new(x, y).expect("point"));
    let text = whole.to_string();
    assert_eq!(
        text,
        format!("thrum1:{}:{take}:f3:t12:1", store.project_id())
    );
    for (fraction, point) in [
        (1.0, None),
        (0.0, point(0.0, 1.0)),
        (0.1 + 0.2, point(0.25, 0.5)),
        (1.0 / 3.0, point(0.123_456_789, 1e-5)),
        (1.234_567_890_123_456_7e-7, None),
        (f64::MIN_POSITIVE, None),
    ] {
        let marker = Marker {
            fraction,
            point,
            ..whole.clone()
        };
        let read: Marker = format!("  {marker}\n").parse().expect("read back");
        assert_eq!(read, marker);
        assert_eq!(read.fraction.to_bits(), fraction.to_bits());
    }

    for (bad, named) in [
        (String::new(), "does not start"),
        ("see frame 3".to_owned(), "does not start"),
        (text.replace("thrum1", "thrum"), "does not start"),
        (text[..60].to_owned(), "take"),
        (text.replace(&take.to_hex(), "abc"), "take"),
        (text.replace(":f3", ":3"), "frame"),
        (text.replace(":t12", ":t-1"), "tick"),
        (text.replace(":t12:1", ":t12"), "fraction"),
        (text.replace(":t12:1", ":t12:1.5"), "fraction"),
        (text.replace(":t12:1", ":t12:NaN"), "fraction"),
        (text.replace(":t12:1", ":t12:-0"), "fraction"),
        (text.replace(":t12", ":t012"), "shortest form"),
        (format!("{text}:0.5"), "point"),
        (format!("{text}:0.5,2"), "point"),
        (format!("{text}:0.5,0.5:more"), "after its point"),
        (format!("{text}{}", "0".repeat(200)), "limit"),
    ] {
        match bad.parse::<Marker>() {
            Err(error @ ReviewError::MalformedMarker { .. }) => {
                assert!(error.to_string().contains(named), "{bad}: {error}");
            }
            other => panic!("{bad}: {other:?}"),
        }
    }
    match "thrum2:whatever that version holds".parse::<Marker>() {
        Err(error @ ReviewError::UnsupportedMarkerVersion { .. }) => {
            assert!(error.to_string().contains("version 2"), "{error}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_frames_of_one_paused_tick_keep_their_own_submission_and_extent() {
    let scratch = Scratch::new("marker-resize");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let take = paused_across_a_resize(&store, &scratch);
    for picture in take.captures.iter().filter_map(|f| f.picture.as_ref()) {
        fs::remove_file(store.picture_path(picture.hash)).expect("remove picture");
    }
    let whole = [0, 1].map(|index| Marker::for_frame(&take, index, None).expect("mark"));
    assert_ne!(whole[0].to_string(), whole[1].to_string());

    let point = MarkerPoint::new(0.25, 0.75).expect("point");
    for (index, pixel) in [(0u32, [320, 540]), (1, [225, 1200])] {
        let recorded = &take.captures[index as usize];
        let text = whole[index as usize].to_string();
        let found = store.resolve(&text.parse().expect("read")).expect("find");
        assert_eq!(&found.frame, recorded);
        assert_eq!(found.frame.capture.submission, 40 + u64::from(index));
        assert!(matches!(found.picture, PictureStatus::Unavailable { .. }));
        assert!(found.point.is_none());

        let marked = Marker::for_frame(&take, index, Some(point)).expect("mark");
        let found = store.resolve(&marked).expect("find");
        assert_eq!(&found.frame, recorded);
        let found = found.point.expect("point");
        assert_eq!((found.share, found.pixel), ([0.25, 0.75], pixel));
    }

    // Edited by hand, a marker names no frame rather than a near one.
    let edited = |marker: Marker| store.resolve(&marker).map(|found| found.frame);
    assert!(matches!(
        edited(Marker {
            tick: 11,
            ..whole[0].clone()
        }),
        Err(ReviewError::MarkerTimeMismatch { .. })
    ));
    assert!(matches!(
        edited(Marker {
            fraction: 0.5,
            ..whole[0].clone()
        }),
        Err(ReviewError::MarkerTimeMismatch { .. })
    ));
    assert!(matches!(
        edited(Marker {
            frame_index: 2,
            ..whole[0].clone()
        }),
        Err(ReviewError::MarkerFrameMissing { frame_count: 2, .. })
    ));
}

#[test]
fn a_point_keeps_its_pixel_and_one_over_the_sky_has_no_known_object() {
    // The middle of any pixel comes back as that pixel, at sizes past a 5K display.
    for size in [1u32, 7, 720, 5_120, 7_680] {
        for pixel in 0..size {
            let share = (f64::from(pixel) + 0.5) / f64::from(size);
            let point = MarkerPoint::new(share, share).expect("point");
            let read: MarkerPoint = point.to_string().parse().expect("read back");
            assert_eq!(read.pixel([size, size]), [pixel, pixel]);
        }
    }
    let scratch = Scratch::new("marker-sky");
    let store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let take = paused_across_a_resize(&store, &scratch);
    let corners = [
        (0.0, 0.0, [0, 0]),
        (0.5, 0.0, [640, 0]),
        (1.0, 1.0, [1279, 719]),
    ];
    for (x, y, pixel) in corners {
        let sky = MarkerPoint::new(x, y).expect("point");
        let marker = Marker::for_frame(&take, 0, Some(sky)).expect("mark");
        let point = store.resolve(&marker).expect("find").point.expect("point");
        assert_eq!(point.pixel, pixel);
        assert_eq!(point.object, None);
    }
}

#[test]
fn a_take_that_is_gone_is_named_and_no_frame_stands_in() {
    let scratch = Scratch::new("marker-gone");
    let mut store = TakeStore::open(scratch.path().join("store")).expect("open store");
    let add = |store: &TakeStore, label: &str, seed: u64| {
        let input = sample_take_input(scratch.path(), label, false, seed, 1, 256, true);
        store.add_take(&input).expect("add take")
    };
    let gone = add(&store, "one", 1);
    let marker = Marker::for_frame(&store.open_take(gone).expect("open"), 0, None).expect("mark");
    // The same turn again, but the budget now has room for one take.
    store
        .set_budget(store.stored_bytes().expect("measure") + 8)
        .expect("set budget");
    let kept = add(&store, "two", 2);
    assert_eq!(store.list_takes().expect("list").len(), 1);
    assert_ne!(gone, kept);
    match store.resolve(&marker) {
        Err(error @ ReviewError::TakeNotFound(id)) => {
            assert_eq!(id, gone);
            assert!(error.to_string().contains(&gone.to_hex()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_foreign_marker_is_refused_with_both_projects_and_a_clone_is_not_foreign() {
    let (a, b, clone) = (
        Scratch::new("marker-a"),
        Scratch::new("marker-b"),
        Scratch::new("marker-clone"),
    );
    let ours = TakeStore::open_project(a.path()).expect("open A");
    let take = paused_across_a_resize(&ours, &a);
    let marker = Marker::for_frame(&take, 0, None).expect("mark");

    let theirs = TakeStore::open_project(b.path()).expect("open B");
    match theirs.resolve(&marker) {
        Err(error @ ReviewError::ForeignProject { .. }) => {
            let text = error.to_string();
            assert!(text.contains(ours.project_id().as_str()), "{text}");
            assert!(text.contains(theirs.project_id().as_str()), "{text}");
        }
        other => panic!("{other:?}"),
    }

    // Git keeps the identifier and not the takes. A clone knows the marker is its own project's
    // and says the take isn't here.
    let kept = fs::read(a.path().join(".thrum/project-id")).expect("read identifier");
    fs::create_dir_all(clone.path().join(".thrum")).expect("create folder");
    fs::write(clone.path().join(".thrum/project-id"), kept).expect("write identifier");
    let cloned = TakeStore::open_project(clone.path()).expect("open clone");
    assert_eq!(cloned.project_id(), ours.project_id());
    assert!(matches!(
        cloned.resolve(&marker),
        Err(ReviewError::TakeNotFound(id)) if id == take.id
    ));

    // A store made before the file existed keeps its identifier, and so does one whose takes
    // were deleted.
    fs::remove_file(a.path().join(".thrum/project-id")).expect("remove identifier");
    fs::write(a.path().join(".thrum/.gitignore"), "*\n").expect("write old ignore file");
    let reopened = TakeStore::open_project(a.path()).expect("reopen A");
    assert_eq!(reopened.project_id(), ours.project_id());
    assert!(reopened.resolve(&marker).is_ok());
    let ignore = fs::read_to_string(a.path().join(".thrum/.gitignore")).expect("read ignore file");
    assert!(ignore.contains("!project-id"), "{ignore}");
    fs::remove_dir_all(a.path().join(".thrum/takes")).expect("delete takes");
    let emptied = TakeStore::open_project(a.path()).expect("reopen A again");
    assert_eq!(emptied.project_id(), ours.project_id());
}
