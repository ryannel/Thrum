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

pub(super) fn run(gpu: &thrum_test_support::Gpu, directory: &Path) {
    support::island::with_cooked_island("proof_gpu::proof_driver", || {
        let record = run_cooked(gpu, directory);
        std::fs::write(
            directory.join("wp7-capture.json"),
            serde_json::to_vec_pretty(&record).expect("WP7 capture JSON"),
        )
        .expect("WP7 capture record");
    });
}

#[expect(clippy::too_many_lines, reason = "single WP7 T2 capture pass")]
fn run_cooked(gpu: &thrum_test_support::Gpu, directory: &Path) -> Value {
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

    // 2. WP7.6: Dawn, noon, sunset, night on stream (sill/pool/foam, riffle) FIRST so the
    //    foam window stays on the stream with mature resided foam across all 4 hours, then
    //    capture all 4 hours at river-mouth. Use a valley-aligned sunset azimuth (195 deg,
    //    6 deg elevation) so warm sunset light reaches the foaming stream reach directly.
    let hours = [
        (4.0_f32, 85.0_f32, "dawn"),
        (60.0_f32, 165.0_f32, "noon"),
        (6.0_f32, 195.0_f32, "sunset"),
        (-12.0_f32, 195.0_f32, "night"),
    ];
    let mut wp7_6 = Vec::new();
    for (elev, azim, hour_name) in hours {
        for (view, view_name) in [(2, "stream-sill-foam"), (17, "stream-riffle")] {
            *override_cam.lock().expect("cam") = river::VIEWS[view].1;
            f.parameters(&format!(
                r#"{{"camera.river":{view},"sun.elevation":{elev},"sun.azimuth":{azim}}}"#
            ));
            advance(&mut f, &mut time, 4);
            time += 1.0 / 30.0;
            wp7_6.push(capture_frame(
                &mut f,
                time,
                &format!("wp7_6_{hour_name}_{view_name}"),
                directory,
            ));
        }
    }
    for (elev, azim, hour_name) in hours {
        *override_cam.lock().expect("cam") = river::VIEWS[12].1;
        f.parameters(&format!(
            r#"{{"camera.river":12,"sun.elevation":{elev},"sun.azimuth":{azim}}}"#
        ));
        advance(&mut f, &mut time, 4);
        time += 1.0 / 30.0;
        wp7_6.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_6_{hour_name}_river-mouth"),
            directory,
        ));
    }

    // 3. WP7.2: TAAU realtime sequences (pan along stream at 2m, still riffle & narrows foam,
    //    walk along river bank at 5m, camera cut, and toggling river.enabled while Lake & Sea
    //    stay intact). Re-warm stream foam first after returning from river-mouth.
    let mut wp7_2 = Vec::new();
    *override_cam.lock().expect("cam") = river::VIEWS[4].1;
    f.parameters(
        r#"{"camera.river":4,"sun.elevation":48,"sun.azimuth":165,"river.enabled":true,"river.flow_bands":true}"#,
    );
    advance(&mut f, &mut time, 45);

    // Still on narrows' mature resided foam (12 continuous 1/30 s frames)
    for step in 0..12 {
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_narrows_still_{step:02}"),
            directory,
        ));
    }
    // Still on riffle (12 continuous 1/30 s frames)
    *override_cam.lock().expect("cam") = river::VIEWS[17].1;
    f.parameters(r#"{"camera.river":17}"#);
    advance(&mut f, &mut time, 6);
    for step in 0..12 {
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_riffle_still_{step:02}"),
            directory,
        ));
    }
    // Continuous player-speed pan along the foaming stream at 2 m height (~0.11 m/frame = 3.3 m/s)
    let pan_start_z = -74.0_f32;
    let pan_cam = |step: u16| {
        let z = pan_start_z + f32::from(step) * 0.11;
        let frac = f32::from(step) / 17.0;
        Camera::look_at(
            [176.2, 19.0 - frac * 0.18, z],
            [180.0, 16.8 - frac * 0.15, z + 7.5],
            66.0,
        )
    };
    *override_cam.lock().expect("cam") = pan_cam(0);
    advance(&mut f, &mut time, 12);
    for step in 0_u16..18 {
        *override_cam.lock().expect("cam") = pan_cam(step);
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_stream_pan_{step:02}"),
            directory,
        ));
    }
    // Camera cut from stream narrows (4) to lower river bank (11): before + first 3 frames after cut
    *override_cam.lock().expect("cam") = river::VIEWS[4].1;
    f.parameters(r#"{"camera.river":4}"#);
    advance(&mut f, &mut time, 4);
    time += 1.0 / 30.0;
    wp7_2.push(capture_frame(&mut f, time, "wp7_2_cut_before", directory));
    *override_cam.lock().expect("cam") = river::VIEWS[11].1;
    f.parameters(r#"{"camera.river":11}"#);
    for step in 0..3 {
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_cut_after_{step}"),
            directory,
        ));
    }
    // Continuous player-speed walk along the lower river bank at 5 m height (~0.12 m/frame = 3.6 m/s)
    let walk_cam = |step: u16| {
        let x = 250.0 + f32::from(step) * 0.12;
        let frac = f32::from(step) / 17.0;
        Camera::look_at(
            [x, 11.4 - frac * 0.25, 13.0],
            [x + 8.0, 6.8 - frac * 0.25, 4.0],
            65.0,
        )
    };
    *override_cam.lock().expect("cam") = walk_cam(0);
    advance(&mut f, &mut time, 15);
    for step in 0_u16..18 {
        *override_cam.lock().expect("cam") = walk_cam(step);
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_river_walk_{step:02}"),
            directory,
        ));
    }
    // Toggle river.enabled off and back on at:
    // (a) overlook (8) showing Island lake & Sea staying intact while only the rivers disappear
    // (b) river mouth (12) showing Sea staying intact while only the river disappears
    for (view, tag) in [(8, "overlook"), (12, "mouth")] {
        *override_cam.lock().expect("cam") = river::VIEWS[view].1;
        f.parameters(&format!(
            r#"{{"camera.river":{view},"river.enabled":true}}"#
        ));
        advance(&mut f, &mut time, 4);
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_toggle_{tag}_on_before"),
            directory,
        ));
        f.parameters(r#"{"river.enabled":false}"#);
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_toggle_{tag}_off_0"),
            directory,
        ));
        f.parameters(r#"{"river.enabled":true}"#);
        time += 1.0 / 30.0;
        wp7_2.push(capture_frame(
            &mut f,
            time,
            &format!("wp7_2_toggle_{tag}_on_0"),
            directory,
        ));
    }

    // 4. WP7.7: Continuous realtime underwater crossing sequences in stream's pool behind the sill
    //    and river's lower pool (18 frames at 1/30 s: descend smoothly from +0.45 m above water
    //    through the split-lens waterline down to -0.35 m underwater, then pitch smoothly up to
    //    the TIR underside & Snell's window and down to the sunlit bed).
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
        let sub_y = (lvl - 0.35).max(bed + 0.25);
        let dive_cam = |step: u16| {
            let (eye_y, target_y) = if step < 12 {
                // Smoothly descend from +0.45 m above water through lvl + 0.01 m down to sub_y.
                let t = f32::from(step) / 11.0;
                let eye = (lvl + 0.45) * (1.0 - t) + sub_y * t;
                let tgt = (lvl - 0.08) * (1.0 - t) + sub_y * t;
                (eye, tgt)
            } else if step < 15 {
                // Smoothly pitch up toward the overhead TIR underside & Snell's window.
                let t = f32::from(step - 11) / 3.0;
                (sub_y, sub_y * (1.0 - t) + (lvl + 2.2) * t)
            } else {
                // Smoothly pitch down toward the sunlit river bed.
                let t = f32::from(step - 14) / 3.0;
                (sub_y, sub_y * (1.0 - t) + (bed - 0.35) * t)
            };
            Camera::look_at(
                [xz[0], eye_y, xz[1]],
                [xz[0] + forward[0], target_y, xz[1] + forward[1]],
                68.0,
            )
        };
        *override_cam.lock().expect("cam") = dive_cam(0);
        advance(&mut f, &mut time, 4);
        for step in 0_u16..18 {
            *override_cam.lock().expect("cam") = dive_cam(step);
            time += 1.0 / 30.0;
            wp7_7.push(capture_frame(
                &mut f,
                time,
                &format!("wp7_7_{site_name}_dive_{step:02}"),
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
