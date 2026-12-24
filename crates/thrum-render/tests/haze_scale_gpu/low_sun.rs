//! The exposure of a picture under cloud while the Sun is low.
use std::{f32::consts::PI, time::Duration};

use super::{support, world_light_fixture};
use thrum_render::{
    atmosphere::AtmosphereFrame, present::SurfaceProfile, runtime::SurfaceOutput,
    synthetic::SyntheticView,
};

type Field = fn(u32, u32, u32, u32) -> [f32; 4];

/// The exposure of the first picture, in EV, as the Game SDK asks for it: a meter that faces the
/// Sun, a low-light key and an answer to broad cloud. This scene lights its ground by the clouds and
/// draws none, so there is no eye to look at them.
async fn metered(gpu: &thrum_test_support::Opened, sun: f32, sky: Option<Field>) -> f32 {
    let (up, along) = sun.to_radians().sin_cos();
    // The camera looks along +z and has the Sun behind it.
    let frame = AtmosphereFrame::new([0.0, up, -along], 127_000.0, [1.0; 3], 40.0, 1)
        .expect("low Sun")
        .with_view_volume()
        .with_overlay_exposure_adaptation();
    let extent = [8, 8];
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let surface = Some(SurfaceProfile { format, extent });
    let output = support::drawable(&gpu.device, format, extent);
    let (mut host, _) = world_light_fixture::prepare_host(gpu, frame, sky, surface).await;
    let source = host.source_mut();
    source.view = source
        .view
        .with_incident_exposure(0.0, -2.0, 18.0)
        .and_then(SyntheticView::with_low_light_adaptation)
        .and_then(SyntheticView::with_overcast_adaptation)
        .expect("meter")
        .with_sun_facing_meter(true);
    host.enable_submitted_capture(1).expect("open capture");
    let surface = SurfaceOutput {
        view: &output,
        extent,
    };
    let frame = host.drive(Duration::ZERO, Some(&surface));
    assert!(frame.expect("submit a picture").submitted);
    let image = thrum_test_support::wait::until("low Sun", Duration::from_secs(5), || {
        gpu.device.poll(wgpu::PollType::Poll).expect("poll Metal");
        host.try_submitted_image().expect("read the picture")
    });
    let words = image.exposure_gpu_words.expect("metered exposure");
    f32::from_bits(words[2])
}

pub(super) async fn check(gpu: &thrum_test_support::Opened) {
    let heaps: Field = |_, _, _, _| [0.0, 0.0, 0.0, 0.9];
    let deck: Field = |_, _, _, _| [50.0, 50.0, 50.0, 0.0];
    for sun in [2.0, 4.0, 10.0, 20.0] {
        let open = metered(gpu, sun, None).await;
        let scattered = metered(gpu, sun, Some(heaps)).await;
        assert!(
            (scattered - open).abs() < 0.4,
            "a few clouds with the Sun at {sun} degrees: {open} EV became {scattered}"
        );
        // A deck of 50 candela a square metre puts 157 lux on the ground. Grey ground there is
        // mid-grey at the meter's own EV. The picture shows it 1.6 stops darker for the daylight it
        // lost, and a little more for how dim it is and for a Sun that is about to set.
        let storm = metered(gpu, sun, Some(deck)).await;
        let darker = storm - (157.0_f32 * 0.4).log2();
        assert!(
            (2.0..2.6).contains(&darker),
            "a storm with the Sun at {sun} degrees shows the ground {darker} stops dark"
        );
    }
    // Under a deck that lets part of the light through, no picture is brighter than the one before
    // it as the Sun sets.
    let dusk: [(f32, f32, Field); 4] = [
        (4.0, 300.0, |_, _, _, _| [300.0, 300.0, 300.0, 0.0]),
        (0.0, 50.0, |_, _, _, _| [50.0, 50.0, 50.0, 0.0]),
        (-3.0, 5.0, |_, _, _, _| [5.0, 5.0, 5.0, 0.0]),
        (-6.0, 0.3, |_, _, _, _| [0.3, 0.3, 0.3, 0.0]),
    ];
    let mut before = 0.0;
    for (sun, level, deck) in dusk {
        let darker = metered(gpu, sun, Some(deck)).await - (PI * level * 0.4).log2();
        assert!(
            darker > before,
            "with the Sun at {sun} degrees a deck is shown {darker} stops dark, and {before} before"
        );
        before = darker;
    }
}
