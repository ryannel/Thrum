//! Read both paths that consume local mist. The control drives the
//! identical launch and water but supplies no swept volume to the air.
use crate::support::{Fixture, half_value};
use thrum_test_support::readback::{self, Mip};
use water_scene::clouds::passage::Passage;

fn samples(draw: &Fixture, texture: &wgpu::Texture, channel: usize) -> Vec<f32> {
    let bytes = readback::texture(&draw.device, &draw.queue, texture, Mip::level(0), ..);
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|pixel| {
            let i = channel * 2;
            let bits = u16::from_le_bytes([pixel[i], pixel[i + 1]]);
            assert!(bits & 0x7c00 != 0x7c00, "nonfinite fog");
            let value = half_value(bits);
            assert!(value >= 0.);
            value
        })
        .collect()
}

pub(super) fn a_launch_stirs_the_mist_and_its_light() {
    let Some(gpu) = thrum_test_support::gpu("mist over a lake", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let device = crate::support::device(&gpu);
    let [still, stirred] = ["crossing.control", "crossing"].map(|name| {
        let take = name.parse::<Passage>().expect("lake passage");
        let scene = take.build(true).expect("mist over lake");
        let tap = scene.weather.expect("weather");
        let mut draw = Fixture::prepare(device.clone(), [128, 72], scene.game, scene.report);
        let scope = draw.device.push_error_scope(wgpu::ErrorFilter::Validation);
        draw.frame_without_timings(0.);
        let products = tap.ground_condensate_products().expect("mist products");
        // The last channel of the band isolates the shallow layer.
        let start = samples(&draw, &products.band, 3);
        assert!(start.iter().any(|&v| v > 0.01));
        let plane = (products.band.width() * products.band.height()) as usize;
        assert!(start[start.len() - plane..].iter().all(|&v| v == 0.));
        // No camera or GPU work is needed to keep the launch, air
        // and water on the same timeline between these two images.
        for i in 1..58 {
            draw.host
                .advance_without_rendering(std::time::Duration::from_millis(i * 100))
                .expect("commit the crossing without drawing");
        }
        let tick = draw.frame_without_timings(5.8).tick;
        assert_eq!(tick, 347);
        let band = samples(&draw, &products.band, 3);
        let air = samples(&draw, &products.medium.coefficients, 0);
        let reflected = samples(&draw, &products.medium.coefficients, 3);
        assert!(air.iter().any(|&v| v > 0.001));
        let report = tap.front_report().expect("submitted atmosphere");
        let image = draw.image();
        let error = pollster::block_on(scope.pop());
        assert!(error.is_none(), "mist submission: {error:?}");
        (
            start,
            tick,
            report.upload_bytes,
            band,
            air,
            image,
            reflected,
        )
    });
    assert!(still.0 == stirred.0, "mismatched sky at release");
    assert_eq!(still.1, stirred.1);
    assert!(stirred.2 > still.2);
    // A passing body must redistribute droplets in both directions
    // and affect visible pixels. The rest of the lake must stay put.
    let check_change = |a: &[f32], b: &[f32]| {
        let mut more = 0;
        let mut less = 0;
        for (u, v) in a.iter().zip(b) {
            if v - u > 1e-5 {
                more += 1;
            }
            if u - v > 1e-5 {
                less += 1;
            }
        }
        assert!(
            more > 0 && less > 0 && more + less < a.len() / 4,
            "tick {}, gains {more}, losses {less} of {}",
            still.1,
            a.len()
        );
    };
    check_change(&still.3, &stirred.3);
    check_change(&still.4, &stirred.4);
    check_change(&still.6, &stirred.6);
    assert!(
        still
            .5
            .iter()
            .zip(&stirred.5)
            .any(|(a, b)| a.abs_diff(*b) > 2),
        "tick {}",
        still.1
    );
}
