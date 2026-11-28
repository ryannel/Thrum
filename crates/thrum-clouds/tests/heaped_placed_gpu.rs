//! A placed footprint crosses both weather representations on a submitted trace.
use std::{sync::Arc, time::Duration};
use thrum_cloud_model::Field;
use thrum_render::{runtime::DeviceSite, synthetic::SyntheticView};
use thrum_test_support::readback::{Mip, texture};

use crate::{
    placed_fixture::{Fixture, frame, ground, output},
    weather_volume_gpu::read_volume_sample,
};

#[test]
fn heaped_column_never_counts_a_placed_footprint_twice_across_the_volume_edge() {
    let Some(gpu) = thrum_test_support::open(
        "placed/heaped column ownership",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let mut fixture = Fixture::new();
    fixture.config.model.erosion = 0.0;
    fixture.config.model.puff_erosion = 0.0;
    fixture.config.volume.size = 8;
    fixture.config.volume.voxels = vec![5.0, 10.0];
    assert!(fixture.shape.footprint().column([0.0; 2])[0] > 0.0);
    let field = Field::new(
        fixture.config.seed,
        fixture.config.model,
        fixture.config.types.clone(),
    )
    .expect("weather and directed footprint");
    let allowance = 0.12;
    let angle = [0.0, 1.0, 0.0];
    pollster::block_on(async {
        let (mut host, input) = fixture.submit(&gpu, [0.0, 10.0], true, false, angle).await;
        assert!(
            ground(&gpu, &input)
                .as_chunks::<8>()
                .0
                .iter()
                .any(|texel| texel[..2] != [0, 0])
        );
        for ([x, z], expected_band) in [
            ([5.0, 5.0], [1.0, 1.0]),
            ([29.0, 5.0], [0.49, 0.51]),
            ([55.0, 5.0], [0.0, 0.0]),
        ] {
            let expected = field.query([x, 0.0, z], &fixture.state).optical_depth;
            assert!(expected > 2.0 * allowance, "owned footprint at {x},{z}");
            host.continuous_source_mut().view = ray_at(x, z);
            frame(&gpu, &mut host, &output(&gpu), Duration::from_secs(1));
            let volume = input.weather_volume().expect("submitted volume reader");
            let [_, weight] = read_volume_sample(
                &volume.profiles,
                &volume.view,
                &DeviceSite::untracked(gpu.device.clone()),
                &gpu.queue,
                [x - volume.anchor[0], 155.0, z - volume.anchor[1]],
            );
            assert!(
                (expected_band[0]..=expected_band[1]).contains(&weight),
                "submitted volume weight at {x},{z}: {weight}"
            );
            let actual = traced_depth(&gpu, &input);
            assert!(
                (actual - expected).abs() <= allowance,
                "{x},{z}: {actual} vs {expected}"
            );
            assert!(2.0 * expected - actual > allowance);
        }
        let point = [55.0, 0.0, 5.0];
        let placed = field.query(point, &fixture.state).optical_depth;
        let (seed, state, expected) = footprint_overlap(&fixture, point, placed);
        fixture.config.seed = seed;
        fixture.state = Arc::new(state);
        let (mut host, input) = fixture.submit(&gpu, [0.0, 10.0], true, false, angle).await;
        host.continuous_source_mut().view = ray_at(point[0], point[2]);
        host.capture_pixels()
            .expect("vertical mixed endpoint trace");
        let actual = traced_depth(&gpu, &input);
        assert!(
            (actual - expected).abs() <= allowance,
            "mixed far column: {actual} vs {expected}"
        );
        assert!((actual - expected - placed).abs() > allowance);
    });
}

fn footprint_overlap(
    fixture: &Fixture,
    point: [f64; 3],
    placed: f64,
) -> (u32, thrum_cloud_model::State, f64) {
    for seed in 1..=64 {
        let field = Field::new(seed, fixture.config.model, fixture.config.types.clone())
            .expect("heap candidate");
        let mut state = (*fixture.state).clone();
        let mut parameters = state.parameters();
        parameters.coverage = 1.0;
        state.set_target(parameters).expect("raise coverage");
        for tick in 2..=100 {
            state
                .step(tick, 120.0)
                .expect("evolve heap over the footprint");
            let expected = field.query(point, &state).optical_depth;
            if expected > placed + 0.06 {
                return (seed, state, expected);
            }
        }
    }
    panic!("heaped part overlaps directed footprint");
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "small column-centre test coordinates"
)]
fn ray_at(x: f64, z: f64) -> SyntheticView {
    SyntheticView::perspective(
        [x as f32, 2_000.0, z as f32],
        [x as f32, 155.0, z as f32],
        [0.0, 0.0, -1.0],
        crate::placed_fixture::TRACE_FOV,
        1.0,
        0.1,
        200_000.0,
    )
    .expect("vertical trace over the footprint")
}

fn traced_depth(gpu: &thrum_test_support::Opened, input: &thrum_clouds::WeatherInput) -> f64 {
    let trace = input
        .sky_products()
        .expect("submitted trace")
        .fresh_transport;
    let side = trace.width() as usize;
    let data = texture(&gpu.device, &gpu.queue, &trace, Mip::level(0), ..);
    let at = (side * (side / 2) + side / 2) * 8 + 6;
    let word = u16::from_le_bytes([data[at], data[at + 1]]);
    let exponent = i32::from((word >> 10) & 31);
    let fraction = f64::from(word & 1023) / 1024.0;
    let transmission = if exponent == 0 {
        fraction * 2.0_f64.powi(-14)
    } else {
        (1.0 + fraction) * 2.0_f64.powi(exponent - 15)
    };
    -transmission.ln()
}
