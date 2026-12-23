//! The report of a 3D frame: what it chose, what its systems cost and what holds its memory.

use serde_json::Value;
use thrum_link::costs::{
    Bound, Choice, Completed, CostsError, Culled, Gpu, Held, Pictured, Recorder, Scene, Solid,
    Systems,
};

fn held(owner: &str, parts: &[(&str, u64)], missing: Option<&str>) -> Held {
    Held {
        owner: owner.into(),
        parts: parts
            .iter()
            .map(|(name, bytes)| ((*name).into(), *bytes))
            .collect(),
        missing: missing.map(str::to_owned),
    }
}

fn scene() -> Scene {
    Scene {
        choices: vec![Choice {
            part: "reflections".into(),
            asked: "traced with rays".into(),
            chosen: "of what the camera sees".into(),
            why: Some("this device traces no rays".into()),
        }],
        memory: vec![
            held("clouds", &[("noise", 400)], None),
            held("targets", &[("depth", 300), ("scene light", 700)], None),
            held("water", &[], Some("no account is kept")),
        ],
        device_bytes: Some(2_000),
    }
}

fn solid() -> Solid {
    Solid {
        systems: Ok(Systems {
            span_ns: 100.0,
            alone: vec![("sky".into(), 30.0)],
            shared: vec![(vec!["renderer".into(), "water".into()], 50.0)],
            unowned_ns: 15.0,
            idle_ns: 5.0,
        }),
        culling: Ok(Culled {
            judged: 90,
            drawn: 60,
            depth_first: 20,
        }),
        dropped_lights: 3,
        clamped_lights: 0,
        clamped_casters: 1,
    }
}

fn report(scene: Scene, solid: Solid) -> Value {
    let mut recorder = Recorder::default();
    recorder.arm(true);
    recorder.bind(Bound {
        session: 1,
        submission: 7,
        scene: Some(scene),
        ..Bound::default()
    });
    assert_eq!(recorder.report(1, 7).expect("a report")["state"], "pending");
    recorder.complete(Completed {
        tick: 12,
        submission: 7,
        fraction: 1.0,
        extent: [64, 32],
        host_counted_ticks: 0,
        tick_ns: 1,
        extract_ns: 2,
        upload_ns: 3,
        encode_ns: 4,
        wall_ns: 10,
        render_ns: 10,
        gpu: Some(Gpu::NotRequested),
        sprites: None,
        solid: Some(solid),
        interface_dropped_rows: None,
        uploaded_rows: 0,
        uploaded_bytes: 0,
        sheet_generation: None,
    });
    recorder.pictured(
        1,
        7,
        Pictured {
            device_generation: 1,
            tick: 12,
        },
    );
    recorder.report(1, 7).expect("a report")
}

#[test]
fn a_3d_frame_says_what_was_chosen_and_who_holds_its_memory() {
    let report = report(scene(), solid());
    assert_eq!(report["choices"][0]["why"], "this device traces no rays");
    let owners = report["memory"]["owners"].as_array().unwrap();
    assert_eq!(owners[0]["owner"], "targets");
    assert_eq!(owners[0]["bytes"], 1_000);
    assert_eq!(owners[0]["parts"][0]["name"], "scene light");
    assert_eq!(report["memory"]["owned_bytes"], 1_400);
    assert_eq!(report["memory"]["unowned_bytes"], 600);
    // What nobody counted carries the reason and no zero.
    let water = owners.iter().find(|held| held["owner"] == "water").unwrap();
    assert!(water["bytes"].is_null());
    assert_eq!(water["reason"], "no account is kept");

    assert_eq!(report["systems"]["alone"][0]["system"], "sky");
    assert_eq!(report["systems"]["shared"][0]["ns"], 50.0);
    assert_eq!(report["culling"]["drawn"], 60);
    assert_eq!(report["lights"]["left_out"], 3);
}

#[test]
fn a_number_that_is_missing_carries_its_reason() {
    let report = report(
        Scene {
            device_bytes: None,
            ..scene()
        },
        Solid {
            systems: Err("device has no timestamp queries".into()),
            culling: Err("nothing is culled".into()),
            ..solid()
        },
    );
    for (section, reason) in [
        ("systems", "device has no timestamp queries"),
        ("culling", "nothing is culled"),
    ] {
        assert_eq!(report[section]["state"], "unavailable");
        assert_eq!(report[section]["reason"], reason);
    }
    assert!(report["memory"]["device_bytes"].is_null());
    assert!(report["memory"]["unowned_bytes"].is_null());
}

#[test]
fn a_picture_nobody_kept_is_refused_by_name() {
    let mut recorder = Recorder::default();
    recorder.arm(false);
    assert!(matches!(
        recorder.report(4, 9),
        Err(CostsError::Unknown { .. })
    ));
}
