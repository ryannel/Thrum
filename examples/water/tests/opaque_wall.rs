//! The fourth WP7 review's flat-ground wall fixture, with fresh slot history for each arm.
use std::sync::{Arc, Mutex};

use glam::{DVec3, DVec4, Mat4, Vec3};
use thrum_render::synthetic::SyntheticView;
use thrum_water::{Optics, Profile, Water};
use thrum_water_model::{Bed, Body, BodyKind, Hollows, Map, NO_HOLLOW, Stage};

use super::support::{
    device,
    optics::{Panel, Rig, camera, sun},
};

const EYE: [f32; 3] = [0.0, 0.7, -1.40];
const LEVELS: [f64; 3] = [-0.15, -0.26, -0.02];
const GRADE: f64 = 0.02;

fn in_hollow(x: f64, z: f64) -> bool {
    x.abs() < 0.66 && x.abs() > 0.05 && (-0.30..0.20).contains(&z)
}

fn map(lake: bool) -> Map {
    let outer = (0..81 * 81)
        .map(|i| {
            let x = -4.0 + f64::from(i % 81) * 0.1;
            let z = -2.0 + f64::from(i / 81) * 0.1;
            if x.abs() < 2.1 && (1.3..4.5).contains(&z) {
                -0.30
            } else {
                GRADE
            }
        })
        .collect();
    let bed = Bed::new([-4.0, -2.0], 0.1, [81; 2], outer).expect("coarse basin");
    let (heights, labels) = (0..40 * 19)
        .map(|i| {
            let x = -1.95 + f64::from(i % 40) * 0.1;
            let z = -0.95 + f64::from(i / 40) * 0.1;
            if in_hollow(x, z) {
                (-0.40, u32::from(x > 0.0))
            } else if z >= 1.0 {
                (-0.30, 1)
            } else {
                (GRADE, NO_HOLLOW)
            }
        })
        .unzip();
    let hollow = Hollows::new(
        [-2.0, -1.0],
        0.1,
        [40, 19],
        heights,
        labels,
        LEVELS[..2].to_vec(),
    )
    .expect("two hollows");
    let body = |kind, name: &str, level| Body {
        kind,
        name: name.into(),
        level,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 1.0,
        gains: [0.0; 4],
    };
    let mut bodies = vec![body(BodyKind::Hollows(hollow), "potholes", 0.0)];
    if lake {
        bodies.push(body(
            BodyKind::Basin { seed: [0.0, 2.0] },
            "lake",
            LEVELS[2],
        ));
    }
    Map::prepare(
        bed,
        bodies,
        thrum_water_model::Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("yard map")
}

fn panels(wall_top: f32) -> [Panel; 9] {
    let solid = |centre, half_size| Panel {
        centre,
        half_size,
        radiant: false,
    };
    let post = |centre, half_size| Panel {
        centre,
        half_size,
        radiant: true,
    };
    [
        solid([0.0, -0.19, -0.05], [0.05, 0.21, 0.25]),
        post([-0.31, 0.72, 0.06], [0.075, 1.02, 0.075]),
        post([0.31, 0.72, 0.06], [0.075, 1.12, 0.075]),
        solid([-1.33, -0.14, -0.40], [0.67, 0.16, 0.60]),
        solid([1.33, -0.14, -0.40], [0.67, 0.16, 0.60]),
        solid([0.0, -0.14, -0.65], [0.66, 0.16, 0.35]),
        solid([0.0, -0.14, 0.75], [2.1, 0.16, 0.55]),
        solid([0.0, -0.42, 1.60], [2.1, 0.02, 3.0]),
        solid(
            [0.0, wall_top.midpoint(-0.31), 0.7],
            [3.0, wall_top.midpoint(0.31), 0.2],
        ),
    ]
}

fn blocked(eye: DVec3, ray: DVec3, t: f64, panel: &Panel) -> bool {
    let center = Vec3::from_array(panel.centre).as_dvec3();
    let half = Vec3::from_array(panel.half_size).as_dvec3();
    let a = (center - half - eye) / ray;
    let b = (center + half - eye) / ray;
    let enter = a.min(b).max_element().max(0.0);
    enter < t && enter < a.max(b).min_element()
}

// Analytic intersections with authored rectangles and opaque boxes, not the
// map sampler, submitted depth, or production selector. Keep the lake witnesses
// away from the interpolated bank and require clear entry at grade.
fn visible_pixels(view: &SyntheticView, panels: &[Panel], lake: bool) -> [u32; 3] {
    let inverse = Mat4::from_cols_array_2d(&view.view_proj_columns())
        .as_dmat4()
        .inverse();
    let eye = Vec3::from_array(EYE).as_dvec3();
    let mut pixels = [0; 3];
    for y in 0..360 {
        for x in 0..640 {
            let v = inverse
                * DVec4::new(
                    2.0 * (f64::from(x) + 0.5) / 640.0 - 1.0,
                    1.0 - 2.0 * (f64::from(y) + 0.5) / 360.0,
                    1.0,
                    1.0,
                );
            let ray = v.truncate() / v.w - eye;
            if ray.y >= 0.0 {
                continue;
            }
            let grade = eye + ray * ((GRADE - eye.y) / ray.y);
            for (id, level) in LEVELS.into_iter().enumerate() {
                let t = (level - eye.y) / ray.y;
                let water = eye + ray * t;
                let inside = |p: DVec3| match id {
                    0 => p.x < 0.0 && in_hollow(p.x, p.z),
                    1 => p.x > 0.0 && in_hollow(p.x, p.z),
                    _ => lake && p.x.abs() < 1.9 && (1.5..4.3).contains(&p.z),
                };
                if inside(water)
                    && inside(grade)
                    && !panels.iter().any(|panel| blocked(eye, ray, t, panel))
                {
                    pixels[id] += 1;
                }
            }
        }
    }
    pixels
}

#[expect(
    clippy::print_stderr,
    reason = "report Metal submissions and independent areas"
)]
pub(super) fn check(gpu: &thrum_test_support::Gpu) {
    const MAX_FRAMES: usize = 8;
    let render_device = device(gpu);
    let view = camera(EYE, [0.0, -0.05, 1.3], 0.86, 1.0 / 16_000.0);
    for (arm, wall_top, lake, expected) in [
        ("raised, no lake", 1.45, false, [-0.26, -0.15]),
        ("raised, lake present", 1.45, true, [-0.26, -0.15]),
        ("lowered, lake present", 0.02, true, [-0.15, -0.02]),
    ] {
        let panels = panels(wall_top);
        let pixels = visible_pixels(&view, &panels, lake);
        assert!(pixels[0] > 100 && pixels[1] > 100, "{arm}: {pixels:?}");
        if wall_top > 1.0 {
            assert_eq!(pixels[2], 0, "{arm}: {pixels:?}");
        } else {
            assert!(
                pixels[2] > pixels[0] && pixels[0] > pixels[1],
                "{arm}: {pixels:?}"
            );
        }

        let water = Water::mapped(
            Arc::new(Mutex::new(map(lake))),
            thrum_sea_model::Spectrum::still(),
            Profile {
                omit_waves: true,
                scene_mirror: true,
                optics: Some(Optics::default()),
                ..Profile::default()
            },
        )
        .expect("mapped water");
        let report = water.report();
        let mut rig = Rig::with_scene(
            render_device.clone(),
            &view,
            sun(1.0, 0.0),
            &panels,
            None,
            [320, 180],
            |_| {},
        );
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("attach water");

        let measured = (1..=if lake { MAX_FRAMES } else { 1 }).find_map(|frame| {
            let submission = rig.frame();
            let report = report.lock().expect("water report");
            let used_depth = report.submitted_mirror_visibility;
            if frame == 1 {
                assert!(!used_depth, "{arm}: fresh slot history cannot have a visibility sample");
            }
            if lake && !used_depth {
                return None;
            }
            let mut planes = report.submitted_mirrors.expect("submitted mirrors").map(|slot| {
                slot.expect("active mirror slot").level
            });
            planes.sort_unstable_by(f32::total_cmp);
            eprintln!(
                "{arm}: visible pixels left/right/lake {pixels:?}, frame {frame}, submission {}, used opaque depth {used_depth}, planes in m {planes:?}",
                submission.submission_order,
            );
            Some(planes)
        });
        let actual = measured.expect("no matching submitted visibility within eight frames");
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.0005),
            "{arm}: submitted {actual:?}, expected {expected:?}",
        );
    }
}
