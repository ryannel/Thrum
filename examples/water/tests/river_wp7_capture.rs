//! T2 submitted-output captures for RIVERS WP7 visual inspections (WP7.2, WP7.4, WP7.6, WP7.7).
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use thrum_app::sky::Camera;
use thrum_render::runtime::{FrameWorld, SceneSource};
use water_scene::{island::Wind, river};

use super::{
    limits, sample_json,
    support::{self, Fixture},
    take_image,
};

const EXTENT: [u32; 2] = [1280, 720];

fn capture_frame(f: &mut Fixture, time: f64, name: &str, directory: &Path) -> Value {
    f.host
        .enable_submitted_capture_with_limits(2, limits())
        .expect("T2 WP7 capture");
    let sample = f.frame(time);
    let image = take_image(f);
    assert_eq!(sample.submission_order, image.sample.submission_order);
    let file = format!("{name}.rgba");
    std::fs::write(directory.join(&file), &image.rgba).expect("WP7 submitted pixels");
    let view = f
        .host
        .source()
        .frame(
            f.host.world().source(),
            sample.presentation_alpha,
            f.extent,
            None,
        )
        .expect("submitted camera")
        .view;
    let record = json!({
        "name": name,
        "file": file,
        "extent": EXTENT,
        "camera": view.camera_position(),
        "sample": sample_json(&sample),
        "submitted_elapsed": image.submitted_elapsed.as_secs_f64(),
    });
    f.host.recycle_submitted_image(image);
    f.host.disable_submitted_capture();
    record
}

fn advance(f: &mut Fixture, time: &mut f64, ticks: u32) {
    for _ in 0..ticks {
        *time += 1.0 / 30.0;
        f.frame_without_timings(*time);
    }
}

#[expect(clippy::too_many_lines, reason = "single WP7 T2 capture pass")]
pub(super) fn run(gpu: &thrum_test_support::Gpu, directory: &Path) -> Value {
    std::fs::create_dir_all(directory).expect("WP7 capture directory");
    let store = support::river_store();
    let override_cam: Arc<Mutex<Camera>> = Arc::new(Mutex::new(river::VIEWS[4].1));
    let cam_reader = Arc::clone(&override_cam);

    let scene = river::build(Wind::Calm, true, Some(&store)).expect("WP7 river scene");
    let map = scene.map;
    let game = scene
        .game
        .with_temporal_sampling(true)
        .with_presentation_camera(move |_| *cam_reader.lock().expect("camera override"));
    let mut f = Fixture::from_game(gpu, EXTENT, game, scene.report);
    f.warm_cooked();
    // Warm up foam along the stream so ledges and narrows have mature foam streaks.
    let mut time = 0.0;
    f.parameters(r#"{"camera.river":4,"sun.elevation":48,"sun.azimuth":165}"#);
    advance(&mut f, &mut time, 45);

    // 1. WP7.4: Valley wall shadow at low Sun (10 deg and 25 deg, azimuth 85 deg) from 5 m and 60 m.
    let mut wp7_4 = Vec::new();
    for (elev, elev_name) in [(10.0_f32, "sun10"), (25.0_f32, "sun25")] {
        for (view, view_name) in [(4, "narrows-5m"), (2, "sill-5m"), (8, "overlook-60m")] {
            *override_cam.lock().expect("cam") = river::VIEWS[view].1;
            f.parameters(&format!(
                r#"{{"camera.river":{view},"sun.elevation":{elev},"sun.azimuth":85}}"#
            ));
            advance(&mut f, &mut time, 3);
            time += 1.0 / 30.0;
            wp7_4.push(capture_frame(
                &mut f,
                time,
                &format!("wp7_4_{elev_name}_{view_name}"),
                directory,
            ));
        }
    }

    // 2. WP7.6: Dawn, noon, sunset, night on stream (sill/pool/foam, riffle) and river's mouth.
    let mut wp7_6 = Vec::new();
    for (elev, azim, hour_name) in [
        (4.0_f32, 85.0_f32, "dawn"),
        (60.0_f32, 165.0_f32, "noon"),
        (3.0_f32, 275.0_f32, "sunset"),
        (-12.0_f32, 275.0_f32, "night"),
    ] {
        for (view, view_name) in [
            (2, "stream-sill-foam"),
            (17, "stream-riffle"),
            (12, "river-mouth"),
        ] {
            *override_cam.lock().expect("cam") = river::VIEWS[view].1;
            f.parameters(&format!(
                r#"{{"camera.river":{view},"sun.elevation":{elev},"sun.azimuth":{azim}}}"#
            ));
            advance(&mut f, &mut time, 3);
            time += 1.0 / 30.0;
            wp7_6.push(capture_frame(
                &mut f,
                time,
                &format!("wp7_6_{hour_name}_{view_name}"),
                directory,
            ));
        }
    }

    // 3. WP7.2: TAAU realtime sequences (pan along stream at 2m, still riffle & narrows,
    //    walk along river bank at 5m, cut, and toggling river selection).
    let mut wp7_2 = Vec::new();
    f.parameters(
        r#"{"sun.elevation":48,"sun.azimuth":165,"river.enabled":true,"river.flow_bands":true}"#,
    );
    // Still on riffle
    *override_cam.lock().expect("cam") = river::VIEWS[17].1;
    f.parameters(r#"{"camera.river":17}"#);
    advance(&mut f, &mut time, 4);
    for step in 0..4 {
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_riffle_still_{step}"),
            directory,
        ));
    }
    // Still on narrows' foam
    *override_cam.lock().expect("cam") = river::VIEWS[4].1;
    f.parameters(r#"{"camera.river":4}"#);
    advance(&mut f, &mut time, 4);
    for step in 0..4 {
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_narrows_still_{step}"),
            directory,
        ));
    }
    // Camera cut from narrows (4) to river bank (11): before, first frame after cut, second frame after cut.
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_cut_before", directory));
    *override_cam.lock().expect("cam") = river::VIEWS[11].1;
    f.parameters(r#"{"camera.river":11}"#);
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_cut_after_0", directory));
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_cut_after_1", directory));

    // Toggle river selection off and back on at narrows (4): before, first frame off, first frame back on.
    *override_cam.lock().expect("cam") = river::VIEWS[4].1;
    f.parameters(r#"{"camera.river":4}"#);
    advance(&mut f, &mut time, 3);
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(
        &mut f,
        time,
        "wp7_2_toggle_on_before",
        directory,
    ));
    f.parameters(r#"{"river.enabled":false}"#);
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_toggle_off_0", directory));
    f.parameters(r#"{"river.enabled":true}"#);
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_toggle_on_0", directory));

    // Pan along the stream at 2 m height
    for step in 0_u16..6 {
        let frac = f32::from(step) / 5.0;
        let z = -82.0 + frac * 30.0;
        let cam = Camera::look_at(
            [176.0, 19.3 - frac * 0.8, z],
            [180.0, 17.0 - frac * 0.6, z + 8.0],
            66.0,
        );
        *override_cam.lock().expect("cam") = cam;
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_stream_pan_{step}"),
            directory,
        ));
    }
    // Walk along the river bank at 5 m height
    for step in 0_u16..6 {
        let frac = f32::from(step) / 5.0;
        let x = 245.0 + frac * 30.0;
        let cam = Camera::look_at(
            [x, 12.0 - frac * 2.5, 13.0],
            [x + 8.0, 7.0 - frac * 2.5, 4.0],
            65.0,
        );
        *override_cam.lock().expect("cam") = cam;
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_river_walk_{step}"),
            directory,
        ));
    }

    // 4. WP7.7: Underwater crossings in stream's pool behind the sill and river's lower pool.
    let mut wp7_7 = Vec::new();
    let sample_level = |xz: [f64; 2]| -> (f32, f32) {
        let guard = map.lock().expect("river map");
        let s = guard.sample(xz).expect("wet pool point");
        #[expect(clippy::cast_possible_truncation, reason = "camera coords in f32")]
        (s.row.level as f32, s.bed.expect("pool bed height") as f32)
    };
    let (stream_lvl, stream_bed) = sample_level([180.0, -63.0]);
    let (river_lvl, river_bed) = sample_level([335.0, 5.0]);

    for (site_name, xz, lvl, bed, forward) in [
        (
            "stream_pool",
            [180.0_f32, -63.0_f32],
            stream_lvl,
            stream_bed,
            [0.0_f32, 6.0_f32],
        ),
        (
            "river_pool",
            [335.0_f32, 5.0_f32],
            river_lvl,
            river_bed,
            [6.0_f32, 0.0_f32],
        ),
    ] {
        let mid_depth = f32::midpoint(lvl, bed);
        let sub_y = (lvl - 0.35).max(bed + 0.25);
        let poses = [
            ("above", lvl + 0.55, lvl - 0.10),
            ("cross", lvl + 0.01, lvl - 0.05),
            ("under_level", sub_y, sub_y),
            ("under_up", sub_y, lvl + 2.2),
            ("under_down", sub_y.max(mid_depth), bed - 0.3),
        ];
        for (pose_name, eye_y, target_y) in poses {
            let cam = Camera::look_at(
                [xz[0], eye_y, xz[1]],
                [xz[0] + forward[0], target_y, xz[1] + forward[1]],
                68.0,
            );
            *override_cam.lock().expect("cam") = cam;
            advance(&mut f, &mut time, 2);
            time += 1.0 / 30.0;
            wp7_7.push(capture_frame(
                &mut f,
                time,
                &format!("wp7_7_{site_name}_{pose_name}"),
                directory,
            ));
        }
    }

    json!({
        "schema": 1,
        "target": "mac-metal",
        "extent": EXTENT,
        "stream_pool": { "level": stream_lvl, "bed": stream_bed },
        "river_pool": { "level": river_lvl, "bed": river_bed },
        "wp7_4": wp7_4,
        "wp7_6": wp7_6,
        "wp7_2": wp7_2,
        "wp7_7": wp7_7,
    })
}
