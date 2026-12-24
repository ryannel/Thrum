//! Compare the actual direct-light factor with an independent optical
//! integral through the weather at the two surveyed landmarks.
use crate::support::{Fixture, half_value, receiver::receiver};
use std::time::Duration;
use thrum_app::sky::ContentStatus;
use thrum_render::{runtime::CaptureLimits, synthetic::CaptureSource};
use water_scene::clouds::passage::{Passage, Survey};

use super::Device;

// Each column gets a fresh scene. All readbacks of a test complete on the
// same device before the next pair of landmarks is submitted.
fn device(name: &str) -> Option<Device> {
    thrum_test_support::gpu(name, Some(wgpu::Backend::Metal))
        .map(|gpu| crate::support::device(&gpu))
}

pub(super) fn a_ridge_lens_shades_only_what_lies_below_it() {
    let Some(device) = device("lens over a ridge") else {
        return;
    };
    // These probes bracket the upper lens on a single ray.
    // The lower one sits in clear air between the two profiles.
    for (name, lit) in [("ridge.at900", true), ("ridge.layers.at900", false)] {
        let take = name.parse::<Passage>().expect("ridge passage");
        let survey = take.survey().expect("ridge survey");
        let sun = survey.sky(0, 0.).toward_sun();
        let centre = [6450., 5250., -1680.];
        let sites = [-1050., 1500.].map(|d| std::array::from_fn(|i| centre[i] + d * sun[i]));
        let [below, above] = observe(&device, &survey, sites);
        assert!(above > 0.95, "{name} above {above}");
        assert!(
            if lit { below > 0.95 } else { below < 0.08 },
            "{name} below {below}"
        );
    }
}

pub(super) fn direct_sunlight_through_open_weather_matches_its_own_integral() {
    // At the pass the parcel is above the first half-period of
    // travel from the shadow datum. Over the sea the direct beam
    // crosses several release cells on one sheared ice trail.
    // A ridge summit can see over the cap. On the coast one Sun
    // ray skims the broken top while a lower one crosses a roll.
    // Near sunset the peak still lies behind the distant deck.
    check([
        ("winds.at2010", 0.15),
        // A grazing branch through a small elevated thermal at
        // the far station. Most of the direct beam survives.
        ("winds.solar.at1440", 0.16),
        ("veil.at1680", 0.055),
        ("ridge.at180", 0.08),
    ]);
}

pub(super) fn direct_sunlight_through_cloud_streets_matches_its_own_integral() {
    check([
        ("streets.at1110", 0.10),
        // At the summit a thin sunward roll is separated from
        // a much denser roll behind the observer by a clear gap.
        ("streets.solar.at1200", 0.15),
        ("streets.solar.at1980", 0.08),
    ]);
}

pub(super) fn direct_sunlight_under_a_storm_matches_its_own_integral() {
    check([
        // The last wet column still covers the rising branch of
        // the curved cloud-only path beyond the low point.
        ("overcast.solar.at2340", 0.02),
        // The near ray meets a shallow thermal 38 km offshore,
        // then at the end of the daytime run a fading storm stem.
        ("squall.solar.at780", 0.15),
        ("squall.at1800", 0.14),
    ]);
}

/// Passages, each with how far its measured light may lie from the integral.
fn check<const N: usize>(passages: [(&str, f64); N]) {
    let Some(device) = &device("direct sunlight") else {
        return;
    };
    for (name, tolerance) in passages {
        let take = name.parse::<Passage>().expect("weather passage");
        let survey = take.survey().expect("positions");
        let [near, _, far] = survey.landmarks;
        let ray = survey.sky(0, 0.).toward_sun().map(f64::from);
        let (source, state) = take.weather().expect("weather column");
        let field = source.frame(&state);
        let broad = field
            .deck()
            .is_some_and(|deck| deck.width() > 2. * deck.linear_radius());
        let bend = if broad {
            (1. - ray[1] * ray[1])
                / (2. * f64::from(thrum_render::atmosphere::PLANET_RADIUS_METRES))
        } else {
            0.
        };
        let expected = [near, far].map(|point| {
            // Trace the entire 90 or 300 km with independent spacing.
            let count = if broad { 20_000 } else { 6_000 };
            let tau: f64 = (0..count)
                .map(|i| {
                    let distance = (f64::from(i) + 0.5) * 15.;
                    let mut p = std::array::from_fn(|j| f64::from(point[j]) + distance * ray[j]);
                    p[1] += bend * distance * distance;
                    thrum_clouds::front_extinction(&field, p).expect("finite point") * 15.
                })
                .sum();
            (-tau).exp()
        });
        let measured = observe(device, &survey, [near, far]);
        for (reference, light) in expected.into_iter().zip(measured) {
            assert!(
                (reference - light).abs() < tolerance,
                "{name} expected {reference}, measured {light}"
            );
        }
    }
}

fn observe(device: &Device, survey: &Survey, points: [[f32; 3]; 2]) -> [f64; 2] {
    let [near, far] = points.map(|[x, y, z]| format!("vec3f({x:.5},{y:.5},{z:.5})"));
    let probe = receiver(
        "direct sunlight through a weather column",
        format!(
            r"
@fragment fn column_fragment() -> OpaqueFragmentOutput {{
    let rgb=vec3f(cloud_factor({near}),cloud_factor({far}),1.);
    return OpaqueFragmentOutput(vec4f(rgb,1.),vec2f(0.),0.,0xffffffffu);
}}"
        ),
    );
    let scene = survey.column().expect("weather column");
    let game = scene
        .game
        .with_contribution(probe, || ContentStatus::Drawn(1));
    let mut draw = Fixture::prepare(device.clone(), [64, 36], game, scene.report);
    let limits = CaptureLimits {
        staging_slots: 1,
        cpu_buffers: 1,
        ..CaptureLimits::default()
    };
    draw.host
        .enable_submitted_capture_from(1, limits, CaptureSource::SceneLinear)
        .expect("direct-light tap");
    let sample = draw.frame_without_timings(0.);
    let image =
        thrum_test_support::wait::until("submitted direct light", Duration::from_secs(30), || {
            draw.device.poll(wgpu::PollType::Poll).expect("device");
            draw.host.try_submitted_image().expect("read direct light")
        });
    assert_eq!(sample.submission_order, image.sample.submission_order);
    let [a, b, unit] = [0, 2, 4].map(|k| {
        let i = (64 * 18 + 32) * 8 + k;
        half_value(u16::from_le_bytes([image.rgba[i], image.rgba[i + 1]]))
    });
    assert_eq!(unit, 1., "probe must be visible");
    draw.host.recycle_submitted_image(image);
    [a, b].map(f64::from)
}
