//! Sea reflection and the visible cloud layer on the same submitted frame.
#[cfg(target_os = "macos")]
mod clouds_mist;
#[cfg(target_os = "macos")]
mod clouds_sunlight;
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn sea_reads_the_overlaid_reflection_and_draws_before_cloud_transport() {
    use support::Fixture;
    use water_scene::clouds::Selection;

    let Some(gpu) = thrum_test_support::gpu("clouds over sea", Some(wgpu::Backend::Metal)) else { return };
    // Keep scene and temporal history independent. All pairs can use
    // one device and its compiled Metal pipelines. Read back before
    // building the next scene.
    let device = support::device(&gpu.fresh_adapter());
    let Some(selection) = Selection::from_query("?clouds=broken&cloud-sun=low&cloud-height=40") else {
        panic!("broken sky selection");
    };
    let [clear, cloudy] = [false, true].map(|enabled| {
        let scene = selection.build(false, enabled).expect("sea scene");
        let mut scene = Fixture::prepare(
            device.clone(), [64, 36],
            support::proof_presentation(scene.game.with_temporal_sampling(true)),
            scene.report,
        );
        scene.frame_without_timings(0.0);
        scene.frame_without_timings(0.033);
        let passes = scene.host.scene_graph().expect("compiled graph");
        let names: Vec<_> = passes.pass_names().collect();
        let position = |pass| names.iter().position(|name| name.ends_with(pass)).unwrap_or_else(|| panic!("{pass}: {names:?}"));
        if enabled {
            let overlay = position("cloud sky overlay");
            let reflection = names.iter().enumerate().find(|(_, name)| name.starts_with("atmosphere reflection")).expect("reflection filter").0;
            assert!(overlay < reflection && reflection < position("water surface"));
            assert!(position("water surface") < position("cloud trace"));
        }
        scene.image()
    });
    let changed_water = clear.as_chunks::<4>().0.iter().zip(cloudy.as_chunks::<4>().0)
        .skip(64 * 27).filter(|(clear, cloudy)| clear != cloudy).count();
    assert!(changed_water > 64, "weather must reach visible water");
}
}

thrum_test_support::macos_gpu_test! {
fn a_launch_stirs_the_mist_and_its_light() {
    clouds_mist::a_launch_stirs_the_mist_and_its_light();
}
}

thrum_test_support::macos_gpu_test! {
fn a_ridge_lens_shades_only_what_lies_below_it() {
    clouds_sunlight::a_ridge_lens_shades_only_what_lies_below_it();
}
}

thrum_test_support::macos_gpu_test! {
fn direct_sunlight_through_open_weather_matches_its_own_integral() {
    clouds_sunlight::direct_sunlight_through_open_weather_matches_its_own_integral();
}
}

thrum_test_support::macos_gpu_test! {
fn direct_sunlight_through_cloud_streets_matches_its_own_integral() {
    clouds_sunlight::direct_sunlight_through_cloud_streets_matches_its_own_integral();
}
}

thrum_test_support::macos_gpu_test! {
fn direct_sunlight_under_a_storm_matches_its_own_integral() {
    clouds_sunlight::direct_sunlight_under_a_storm_matches_its_own_integral();
}
}

// The same composition must also transport the direct sky before the foreground cloud, including emissive
// point sources at night.
thrum_test_support::macos_gpu_test! {
fn stars_shine_through_a_clear_night() {
    let Some(gpu) = thrum_test_support::gpu("stars over the coast", Some(wgpu::Backend::Metal)) else { return };
    let clear = starlight(&support::device(&gpu), "clear.solar.at8400");
    assert!(clear > 20, "the stars add {clear}");
}
}

thrum_test_support::macos_gpu_test! {
fn an_overcast_deck_hides_the_stars() {
    let Some(gpu) = thrum_test_support::gpu("stars above a deck", Some(wgpu::Backend::Metal)) else { return };
    let bank = starlight(&support::device(&gpu), "overcast.solar.at8400");
    assert!(bank <= 2, "the stars add {bank} under the deck");
}
}

#[cfg(target_os = "macos")]
type Device = (
    wgpu::Device,
    wgpu::Queue,
    thrum_render::capabilities::DeviceCapabilities,
);

/// The most that a sky full of stars brightens a pixel of a passage's upper half.
#[cfg(target_os = "macos")]
fn starlight(device: &Device, passage: &str) -> u8 {
    use support::Fixture;
    use water_scene::clouds::passage::Passage;
    // Change the light behind the clouds. A grid of point sources
    // probes narrow gaps at the tree and ridge silhouettes as well as
    // open sky. The control is below the opposite horizon.
    static LIGHTS: std::sync::LazyLock<Vec<[f32; 4]>> = std::sync::LazyLock::new(|| {
        let mut sky = vec![[0.48, 0.36, -0.8, 9.6e-6]];
        for y in 1_i16..=60 {
            for x in -72_i16..=72 {
                let ray = glam::Vec3::new(f32::from(x), f32::from(y), -36.).normalize();
                sky.push(ray.extend(9.6e-6).to_array());
            }
        }
        sky
    });
    let take = passage.parse::<Passage>().expect("night");
    let [empty, lit] = [false, true].map(|above| {
        let scene = take.skyline().expect("coast");
        let star: &'static [[f32; 4]] = if above {
            &LIGHTS
        } else {
            &[[-0.48, -0.36, 0.8, 9.6e-6]]
        };
        let game = scene
            .game
            .with_stars(star, |_, _, _| glam::Mat3::IDENTITY.to_cols_array_2d());
        let mut draw = Fixture::prepare(
            device.clone(),
            [160, 90],
            support::proof_presentation(game),
            scene.report,
        );
        draw.frame_without_timings(0.);
        draw.frame_without_timings(1. / 60.);
        draw.image()
    });
    // Include silhouettes in the upper half. Tolerate a code of
    // rounding on otherwise identical pixels.
    empty
        .iter()
        .zip(&lit)
        .take(4 * 160 * 45)
        .map(|(a, b)| b.saturating_sub(*a))
        .max()
        .expect("visible sky pixels")
}

#[cfg(target_os = "macos")]
mod clouds_capture;

thrum_test_support::macos_gpu_test! {
fn capture_selected_water_weather() {
    if let Some(mode) = std::env::var_os("THRUM_WATER_CLOUD_CAPTURE") {
        let gpu = thrum_test_support::gpu("water weather capture", Some(wgpu::Backend::Metal)).expect("Metal");
        clouds_capture::run(&gpu, &mode);
    }
}
}
