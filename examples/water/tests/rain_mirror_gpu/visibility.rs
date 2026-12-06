//! An independent screen-area count compared with a submitted Metal slot.
use glam::{DVec4, Mat4, Vec3};
use std::sync::{Arc, Mutex};
use thrum_water::{Optics, Profile, Water};
use thrum_water_model::{Bed, Body, BodyKind, Hollows, Map, NO_HOLLOW, Stage};

use super::support::{
    device,
    optics::{Panel, Rig, camera, sun},
};

const EYE: [f32; 3] = [0.0, 0.45, -1.40];
const TARGET: [f32; 3] = [0.0, -0.05, 1.3];
const EXTENT: [u32; 2] = [320, 180];
const NEAR: f64 = -0.15;
const FAR: f64 = -0.02;

fn terrain(x: f64, z: f64, ridge: bool) -> (f64, u32) {
    if (-0.50..0.50).contains(&x) && (-0.30..0.20).contains(&z) {
        (-0.30, 0)
    } else if z >= 1.0 {
        (-0.30, 1)
    } else if ridge && (0.50..0.90).contains(&z) {
        (1.45, NO_HOLLOW)
    } else {
        (0.02, NO_HOLLOW)
    }
}

fn pools(ridge: bool, far_wet: bool) -> Map {
    // The finer authored bed alone has the ridge. A flat coarse bed
    // must not let obscured water through the hollows rectangle.
    let bed = Bed::new([-3.0, -2.0], 1.0, [7; 2], vec![-0.3; 49]).expect("coarse bed");
    let (heights, labels) = (0..1600)
        .map(|i| {
            terrain(
                -1.95 + f64::from(i % 40) * 0.1,
                -0.95 + f64::from(i / 40) * 0.1,
                ridge,
            )
        })
        .unzip();
    let hollow = Hollows::new(
        [-2.0, -1.0],
        0.1,
        [40; 2],
        heights,
        labels,
        vec![NEAR, if far_wet { FAR } else { -0.30 }],
    )
    .expect("two pools");
    Map::prepare(
        bed,
        vec![Body {
            kind: BodyKind::Hollows(hollow),
            name: "two pools".into(),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 1.0,
            gains: [0.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("pool map")
}

fn visible_pixels(inverse: glam::DMat4, top: f32, far_wet: bool) -> [u32; 2] {
    let eye = Vec3::from_array(EYE).as_dvec3();
    let mut pixels = [0, 0];
    for y in 0..EXTENT[1] {
        for x in 0..EXTENT[0] {
            let v = inverse
                * DVec4::new(
                    (2.0 * (f64::from(x) + 0.5) / f64::from(EXTENT[0])) - 1.0,
                    1.0 - 2.0 * (f64::from(y) + 0.5) / f64::from(EXTENT[1]),
                    1.0,
                    1.0,
                );
            let dir = (v.truncate() / v.w - eye).normalize();
            if dir.y >= 0.0 {
                continue;
            }
            for (id, level) in [NEAR, FAR].into_iter().enumerate() {
                let t = (level - eye.y) / dir.y;
                let p = eye + dir * t;
                let in_pool = if id == 0 {
                    (-0.50..0.50).contains(&p.x) && (-0.30..0.20).contains(&p.z)
                } else {
                    far_wet && p.x.abs() < 2.0 && (1.0..3.0).contains(&p.z)
                };
                if !in_pool {
                    continue;
                }
                let t_lip = (0.50 - eye.z) / dir.z;
                if dir.z > 0.0 && t_lip < t && (eye + dir * t_lip).y < f64::from(top) {
                    continue;
                }
                pixels[id] += 1;
            }
        }
    }
    pixels
}

#[expect(
    clippy::print_stderr,
    reason = "report the independent screen areas and submitted planes"
)]
pub(super) fn check(gpu: &thrum_test_support::Gpu) {
    let view = camera(EYE, TARGET, 0.86, 1.0 / 16_000.0);
    let inverse = Mat4::from_cols_array_2d(&view.view_proj_columns())
        .as_dmat4()
        .inverse();
    let mut high_near = None;
    for (ridge, far_wet, expected) in [(false, true, FAR), (true, true, NEAR), (true, false, NEAR)]
    {
        let water = Water::mapped(
            Arc::new(Mutex::new(pools(ridge, far_wet))),
            thrum_sea_model::Spectrum::still(),
            Profile {
                omit_waves: true,
                scene_mirror: true,
                optics: Some(Optics::default()),
                ..Profile::default()
            },
        )
        .expect("water fixture");
        let report = water.report();
        let top = if ridge { 1.45 } else { 0.02 };
        let panels = [
            Panel {
                centre: [0.0, -0.32, 1.0],
                half_size: [2.0, 0.02, 2.0],
                radiant: false,
            },
            Panel {
                centre: [0.0, (top - 0.31) * 0.5, 0.7],
                half_size: [3.0, f32::midpoint(top, 0.31), 0.2],
                radiant: false,
            },
        ];
        let mut rig = Rig::with_scene(
            device(&gpu.fresh_adapter()),
            &view,
            sun(1.0, 0.0),
            &panels,
            None,
            EXTENT,
            |_| {},
        );
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("fixture contribution");
        rig.host
            .set_quality_knob("water.mirror_view_count", 1)
            .expect("one view");
        drop(rig.scene_colour());
        let draws = report
            .lock()
            .expect("water report")
            .submitted_mirrors
            .expect("submitted mirrors");
        let plane = f64::from(draws[0].expect("selected view").level);
        let pixels = visible_pixels(inverse, top, far_wet);
        eprintln!(
            "ridge={ridge} far_wet={far_wet}, independent areas: {pixels:?}, Metal plane: {plane:.3}"
        );
        if ridge {
            assert!(pixels[0] > 100 && pixels[1] == 0, "{pixels:?}");
            assert_eq!(pixels[0], *high_near.get_or_insert(pixels[0]));
        } else {
            assert!(pixels[1] > pixels[0] && pixels[0] > 100, "{pixels:?}");
        }
        assert!((plane - expected).abs() < 1e-6);
        assert!(draws[1].is_none());
    }
}
