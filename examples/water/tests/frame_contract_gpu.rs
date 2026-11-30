//! Submitted depth, motion and reset behavior against the independent f64 model.
#[cfg(target_os = "macos")]
use crate::support;

#[cfg(target_os = "macos")]
fn displayed_seconds(sample: &thrum_render::runtime::FrameSample) -> f64 {
    (sample.tick as f64 - 1.0 + f64::from(sample.presentation_alpha)) / 60.0
}
use thrum_render::{contribution::SceneContributions, synthetic::Reconstruction};
thrum_test_support::macos_gpu_test! {
#[expect(
    clippy::cast_possible_truncation,
    reason = "the independent f64 oracle is projected into the renderer's bounded f32 camera"
)]
fn tick_and_repeat_motion_follow_the_cpu_surface() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "tick_and_repeat_motion_follow_the_cpu_surface",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    let mut fixture = support::Fixture::temporal(&test_gpu, [384, 216]);
    let _map = fixture.signal(0.45);
    assert_eq!(fixture.host.reconstruction(), Reconstruction::Taau);
    let cpu = thrum_sea_model::LongWaves::new(vec![support::component(0.45)], 0.1).expect("oracle");
    let matrix = support::matrix(fixture.extent, 2.0);
    let first = fixture.frame(0.2);
    let mut previous = displayed_seconds(&first);
    let mut previous_tick = first.tick;
    assert!(
        fixture
            .witness()
            .iter()
            .any(|p| p[2] > 65000.0 && p[0] > 0.1)
    );
    let creations = fixture.host.pipeline_creation_count();
    let mut crest_reversal = false;
    for (index, seconds) in [0.208_333_333, 0.216_666_666, 0.225, 2.437, 2.736].into_iter().enumerate() {
        if index >= 3 {
            let last = fixture.host.last_submission();
            let mut advance = if index == 3 { 0.275 } else { 2.487 };
            while advance < seconds - 0.1 {
                fixture.host.advance_without_rendering(std::time::Duration::from_secs_f64(advance))
                    .expect("admit source ticks without an image");
                advance += 0.05;
            }
            let candidate = fixture.host.advance(std::time::Duration::from_secs_f64(seconds - 0.04))
                .expect("intervening world advance").encode_scene().expect("encode intervening attempt");
            assert!(candidate.can_acquire_surface(), "actually encoded the discarded image");
            candidate.skip();
            assert_eq!(fixture.host.last_submission(), last);
        }
        let sample = fixture.frame(seconds);
        let time = displayed_seconds(&sample);
        let tick_gap = sample.tick - previous_tick;
        if index >= 3 {
            assert!(tick_gap > 2, "forward skip spans several ticks");
        } else {
            assert!(tick_gap <= 1, "repeat or single source tick");
        }
        let witness = fixture.witness();
        for [x, y] in [[192, 160], [150, 190], [230, 210]] {
            let p = witness[(y * fixture.extent[0] + x) as usize];
            assert!(
                p[0] > 0.1 && p[1] > 0.0 && p[2].abs() < 100.0,
                "frame inputs {p:?}"
            );
            let world = support::world_at(matrix, fixture.extent, [x, y], p[1]);
            let expected = cpu
                .evaluate([f64::from(world.x), f64::from(world.z)], time)
                .expect("surface");
            assert!(
                (f64::from(world.y) - expected.height).abs() < 0.035,
                "height {world:?} vs {}",
                expected.height
            );
            let horizontal = [f64::from(world.x), f64::from(world.z)];
            let mut rest = horizontal;
            for _ in 0..4 {
                let drawn = cpu.forward(rest, time).expect("invert the material point");
                rest = [horizontal[0] - drawn.displacement[0], horizontal[1] - drawn.displacement[2]];
            }
            let now = cpu.forward(rest, time).expect("submitted destination");
            let then = cpu.forward(rest, previous).expect("submitted source");
            let one_tick = cpu.forward(rest, time - 1.0 / 60.0).expect("one tick earlier");
            let shift = |before: [f64; 3]| glam::Vec3::from_array(std::array::from_fn(|axis| {
                (before[axis] - now.displacement[axis]) as f32
            }));
            let projected = |delta: glam::Vec3| {
                (matrix.project_point3(world + delta) - matrix.project_point3(world))
                    * glam::vec3(fixture.extent[0] as f32 * 0.5, -(fixture.extent[1] as f32) * 0.5, 1.0)
            };
            let motion = projected(shift(then.displacement));
            if tick_gap > 2 {
                let one_tick_motion = projected(shift(one_tick.displacement));
                let extrapolated = projected(glam::Vec3::from_array(
                    now.velocity.map(|v| (v * (previous - time)) as f32),
                ));
                crest_reversal |= motion.y.abs() > 0.75
                    && (motion.y - one_tick_motion.y).abs() > 0.75
                    && motion.y * extrapolated.y < 0.0;
            }
            assert!(
                (p[2] - motion.x).abs() < 0.12 && (p[3] - motion.y).abs() < 0.12,
                "motion {p:?} vs {motion:?}"
            );
        }
        previous = time;
        previous_tick = sample.tick;
    }
    assert!(crest_reversal, "the forward skip crosses a crest and contradicts zero, one-tick and velocity motion");
    assert_eq!(
        fixture.host.pipeline_creation_count(),
        creations,
        "no pipelines during frames"
    );
    let _map = fixture.signal(0.45);
    fixture.frame(2.744);
    assert!(
        fixture
            .witness()
            .iter()
            .any(|p| p[2] > 65000.0 && p[0] > 0.1),
        "rebuild reset"
    );
    fixture
        .host
        .set_scene_contribution(Box::<SceneContributions>::default())
        .expect("absent");
    let before = fixture.host.storage_report();
    let names: Vec<_> = fixture
        .host
        .scene_graph()
        .expect("absent graph")
        .pass_names()
        .map(str::to_owned)
        .collect();
    assert!(
        !names
            .iter()
            .any(|n| n.contains("water") || n.contains("sea "))
    );
    fixture.frame(2.758);
    assert_eq!(
        before,
        fixture.host.storage_report(),
        "absent graph storage stays unchanged"
    );
}
}
