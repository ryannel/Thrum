//! Ruling 7 shadow proof on a river surface and its foam on Metal.
#[cfg(target_os = "macos")]
use super::support;

thrum_test_support::macos_gpu_test! {
fn wall_shadow_cuts_direct_sun_on_river_and_foam_while_keeping_sky_light() {
    use std::sync::{Arc, Mutex};
    use support::optics::{Panel, Rig, camera};
    use thrum_render::{atmosphere::AtmosphereFrame, synthetic::FrameLighting};
    use thrum_sea_model::{Cascade, Spectrum};
    use thrum_water::{Profile, Water};
    use thrum_water_model::{
        Bed, Body, BodyKind, Chart, ChartSamples, FlowSample, Gauge, Map, River, Stage,
    };

    const WIDTH: usize = 24;
    const HEIGHT: usize = 24;
    const SPACING: f64 = 0.5;

    let Some(gpu) = thrum_test_support::gpu("river shade", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let cells = WIDTH * HEIGHT;
    let bed_level = -0.5;
    let water_level = 0.0;

    let build_water = || {
        let mut bed = vec![1.5; cells];
        let mut footprint = vec![false; cells];
        let mut levels = vec![-1.0; cells];
        let mut currents = vec![[0.0; 2]; cells];
        let mut loss = vec![0.0; cells];
        let mut gains = vec![[0.0; 2]; cells];
        for y in 2..(HEIGHT - 2) {
            for x in 2..(WIDTH - 2) {
                let i = y * WIDTH + x;
                bed[i] = bed_level;
                footprint[i] = true;
                levels[i] = water_level;
                currents[i] = [0.0, 0.8];
                // Upper half (y < HEIGHT/2, world z < 0): clean river surface.
                // Lower half (y >= HEIGHT/2, world z >= 0): foaming river surface.
                loss[i] = if y >= HEIGHT / 2 { 450.0 } else { 0.0 };
                gains[i] = [0.25, 0.05];
            }
        }
        let body = Body {
            name: "Shaded reach".into(),
            kind: BodyKind::Chart(Chart {
                levels: levels.clone(),
                currents: currents.clone(),
                footprint,
                ends: Vec::new(),
            }),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 100.0,
            gains: [0.0; 4],
        };
        let mut map = Map::prepare(
            Bed::new([-6.0, -6.0], SPACING, [WIDTH, HEIGHT], bed).expect("river shade bed"),
            vec![body],
            thrum_water_model::Profile {
                margin_height: 0.1,
                swash_ratio: 0.7,
            },
        )
        .expect("river shade map");
        let sample = FlowSample {
            levels,
            currents,
            loss,
            gains,
        };
        map.add_river(River {
            name: "Shaded reach".into(),
            gauges: vec![0.0, 1.0],
            gauge: Gauge::Stage(Stage {
                min: 0.0,
                max: 1.0,
                value: 0.5,
            }),
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![sample.clone(), sample],
                wetting: vec![vec![None; cells]],
            }],
        })
        .expect("river shade reach");
        let spectrum = Spectrum {
            long: Vec::new(),
            cascades: [
                Cascade::new(160.0, &[]).expect("long cascade"),
                Cascade::new(37.0, &[]).expect("mid cascade"),
                Cascade::new(9.0, &[]).expect("short cascade"),
            ],
            tail_slope_variance: 0.0,
        };
        let mut water = Water::mapped(
            Arc::new(Mutex::new(map)),
            spectrum,
            Profile {
                deep_scatter: [0.04, 0.12, 0.16],
                omit_waves: true,
                ..Profile::default()
            },
        )
        .expect("river shade water");
        water.enable_foam([0.0, 0.0]).expect("river shade foam");
        water
    };

    let extent = [64, 48];
    let view = camera([0.0, 7.0, 0.5], [0.0, 0.0, 0.0], 0.85, 1.0);
    // Sun shines from +X at ~37 deg elevation so a wall at x = 0 shadows x < 0 while x > 0 is lit.
    let light = FrameLighting::Atmosphere(
        AtmosphereFrame::new([0.80, 0.60, 0.0], 80_000.0, [1.0; 3], 1.0, 1)
            .expect("slanted Sun"),
    );
    let ground = Panel {
        centre: [0.0, -0.52, 0.0],
        half_size: [10.0, 0.02, 8.0],
        radiant: false,
    };
    // Wall at x = 0 casts a shadow across x in (-3.3, 0) while leaving x > 0 sunlit.
    let half_wall = Panel {
        centre: [0.0, 1.25, 0.0],
        half_size: [0.12, 1.25, 6.0],
        radiant: false,
    };
    // Tall wall outside the camera frustum at x = +5.5 shadows the entire reach (x in -5..5)
    // without obstructing the camera's view of the water.
    let full_wall = Panel {
        centre: [5.5, 4.5, 0.0],
        half_size: [0.2, 4.5, 8.0],
        radiant: false,
    };

    let render = |shadows: bool, panels: &[Panel]| -> Vec<[f32; 3]> {
        let mut rig = Rig::with_scene(
            support::device(&gpu.fresh_adapter()),
            &view,
            light,
            panels,
            None,
            extent,
            |scene| scene.sun_shadows = shadows,
        );
        support::optics::attach(&mut rig, build_water());
        for _ in 0..8 {
            rig.frame();
        }
        rig.scene_colour().1
    };

    let unshadowed = render(false, &[ground, half_wall]);
    let shadowed = render(true, &[ground, half_wall]);
    let sky_only = render(true, &[ground, full_wall]);

    let sample_patch =
        |image: &[[f32; 3]], x_range: std::ops::Range<usize>, y_range: std::ops::Range<usize>| -> f64 {
            let mut sum = 0.0;
            let mut count = 0usize;
            for y in y_range {
                for x in x_range.clone() {
                    let p = image[y * extent[0] as usize + x];
                    sum += f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]);
                    count += 1;
                }
            }
            sum / (count as f64 * 3.0)
        };

    // y = 8..16 samples the clean river surface (z < 0);
    // y = 32..40 samples the foaming river surface (z > 0).
    // x = 18..26 is shadowed (x in -2.2..-1.0); x = 40..48 is sunlit (x in +1.0..+2.2).
    for (label, y_range) in [("river surface", 8..16), ("river foam", 32..40)] {
        let lit_unshadowed = sample_patch(&unshadowed, 40..48, y_range.clone());
        let lit_shadowed = sample_patch(&shadowed, 40..48, y_range.clone());
        let lit_sky = sample_patch(&sky_only, 40..48, y_range.clone());

        let dark_unshadowed = sample_patch(&unshadowed, 18..26, y_range.clone());
        let dark_shadowed = sample_patch(&shadowed, 18..26, y_range.clone());
        let dark_sky = sample_patch(&sky_only, 18..26, y_range.clone());

        let direct_lit = lit_shadowed - lit_sky;
        let direct_dark = (dark_shadowed - dark_sky).max(0.0);

        assert!(
            direct_lit > 0.005,
            "{label}: sunlit half must carry direct Sun (lit={lit_shadowed:.6}, sky={lit_sky:.6})"
        );
        assert!(
            direct_dark < direct_lit * 0.02,
            "{label}: shadowed half direct Sun {direct_dark:.6} must be < 2% of lit {direct_lit:.6} \
             (dark={dark_shadowed:.6}, sky={dark_sky:.6})"
        );
        assert!(
            (dark_shadowed - dark_sky).abs() <= dark_sky * 0.03 + 1e-4,
            "{label}: shadowed half sky light changed ({dark_shadowed:.6} vs {dark_sky:.6})"
        );
        assert!(
            (lit_shadowed - lit_unshadowed).abs() <= lit_unshadowed * 0.02 + 1e-4,
            "{label}: sunlit half changed with shadows on ({lit_shadowed:.6} vs {lit_unshadowed:.6})"
        );
        assert!(
            (dark_unshadowed - lit_unshadowed).abs() <= lit_unshadowed * 0.15 + 1e-3,
            "{label}: scene with shadows off must draw unshadowed ({dark_unshadowed:.6} vs {lit_unshadowed:.6})"
        );
    }
}
}
