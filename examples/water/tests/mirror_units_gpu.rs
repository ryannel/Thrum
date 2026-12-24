//! Metal mirror radiance against an independent reflected path quadrature.
#[cfg(target_os = "macos")]
mod mirror_mist;
#[cfg(target_os = "macos")]
use crate::support;

#[cfg(target_os = "macos")]
const AEROSOL: f32 = 0.00022;
#[cfg(target_os = "macos")]
const EMISSION: f64 = 24_000.0;

#[cfg(target_os = "macos")]
fn green_transmission(start_height: f64, end_height: f64, distance: f64) -> f64 {
    // Rec.709 green projection of the declared eight-node Earth profile.
    const GREEN: [f64; 8] = [
        -0.042_857_476,
        -0.032_444_324,
        0.026_634_296,
        0.462_855_55,
        0.378_189_9,
        0.194_632_63,
        0.054_261_465,
        -0.041_272_02,
    ];
    const RAYLEIGH: [f64; 8] = [
        3.668_017e-5,
        3.019_671_6e-5,
        2.516_967_1e-5,
        1.774_173_7e-5,
        1.353_632_5e-5,
        1.136_824_6e-5,
        9.719_996e-6,
        7.82713e-6,
    ];
    let mut columns = [0.0; 2];
    let step = distance / 4096.0;
    for i in 0..4096 {
        let t = (f64::from(i) + 0.5) / 4096.0;
        let y = (end_height - start_height).mul_add(t, start_height)
            + (t * distance).powi(2) / 12_720_000.0;
        columns[0] += (-y / 8000.0).exp() * step;
        columns[1] += (-y / 1200.0).exp() * step;
    }
    GREEN
        .into_iter()
        .zip(RAYLEIGH)
        .map(|(weight, beta)| weight * (-beta * columns[0] - f64::from(AEROSOL) * columns[1]).exp())
        .sum()
}

#[cfg(target_os = "macos")]
fn fresnel(cosine: f64) -> f64 {
    let ior = 1.333;
    let transmitted = (1.0 - (1.0 - cosine * cosine) / (ior * ior)).sqrt();
    let perpendicular = (cosine - ior * transmitted) / (cosine + ior * transmitted);
    let parallel = (ior * cosine - transmitted) / (ior * cosine + transmitted);
    perpendicular.powi(2).midpoint(parallel.powi(2))
}

#[cfg(target_os = "macos")]
fn colour(gpu: &thrum_test_support::Gpu, distance: f32, scale: f32) -> (f32, f32) {
    use support::optics::{Panel, Rig, attach, camera, sun, water_configured};
    use thrum_water::{Optics, Profile};
    const SIZE: [u32; 2] = [96, 54];
    let height = distance * 0.08;
    let point = [0.0, 0.0, distance];
    let view = camera([0.0, height, 0.0], point, 0.09, 1.0 / 2048.0)
        .with_storage_scale_probe(Some(scale))
        .expect("storage exposure");
    // Match two matte panels across the view axis. The radiant one adds
    // known emission. Their difference cancels air scatter and shared sky terms.
    let panels = [false, true].map(|radiant| Panel {
        centre: [
            if radiant { 0.06 } else { -0.06 } * distance,
            height,
            2.0 * distance + 0.1,
        ],
        half_size: [0.021 * distance, 0.025 * distance, 0.1],
        radiant,
    });
    let mut rig = Rig::with_extent(gpu, &view, sun(height, AEROSOL), &panels, None, SIZE);
    attach(
        &mut rig,
        water_configured(
            None,
            Profile {
                omit_waves: true,
                scene_mirror: true,
                optics: Some(Optics::default()),
                ..Profile::default()
            },
        ),
    );
    let (storage, pixels) = rig.scene_colour();
    let projection = glam::Mat4::from_cols_array_2d(&view.view_proj_columns());
    let [off, on] = panels.map(|panel| {
        let water = glam::Vec3::new(panel.centre[0] * 0.5, 0.0, distance);
        let ndc = projection.project_point3(water);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "both panels project inside the fixture"
        )]
        let x = (ndc.x.midpoint(1.0) * SIZE[0] as f32).floor() as usize;
        pixels[(SIZE[0] * (SIZE[1] / 2)) as usize + x][1]
    });
    (storage, on - off)
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "record the absolute transport and both scales for the target proof"
)]
fn prove(meters: f32, scale: f32) {
    let Some(gpu) = thrum_test_support::gpu("water mirror units", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let height = 0.08 * f64::from(meters);
    let length = f64::from(meters)
        .hypot(height)
        .hypot(0.03 * f64::from(meters));
    let camera_air = green_transmission(height, 0.0, length);
    let mirror_air = green_transmission(0.0, height, length);
    let reflected_emission = fresnel(height / length) * EMISSION;
    let stored = reflected_emission * camera_air * mirror_air * f64::from(scale);
    let (storage, value) = colour(&gpu, meters, scale);
    assert_eq!(storage.to_bits(), scale.to_bits());
    let actual = f64::from(value);
    let tolerance = 0.13 * stored;
    eprintln!(
        "Metal {meters} m per stretch, exposure {scale}: stored {actual:.6} expected {stored:.6}, camera T={camera_air:.4} mirror T={mirror_air:.4}"
    );
    assert!(
        (actual - stored).abs() <= tolerance,
        "{actual} versus {stored}"
    );
    if meters > 1000.0 {
        for wrong in [stored / camera_air, stored * camera_air] {
            assert!(
                (actual - wrong).abs() > tolerance,
                "one-sided or repeated camera air fits {actual}"
            );
        }
    }
}

thrum_test_support::macos_gpu_test! {
fn low_exposure_near_panel() { prove(20.0, 1.0 / 1024.0); }
}
thrum_test_support::macos_gpu_test! {
fn high_exposure_near_panel() { prove(20.0, 1.0 / 64.0); }
}
thrum_test_support::macos_gpu_test! {
fn low_exposure_panel_through_mist() { mirror_mist::extinction(1.0 / 1024.0); }
}
thrum_test_support::macos_gpu_test! {
fn high_exposure_panel_through_mist() { mirror_mist::extinction(1.0 / 64.0); }
}
thrum_test_support::macos_gpu_test! {
fn low_exposure_roof_shadow_in_mist() { mirror_mist::roof_shadow(1.0 / 1024.0, false); }
}
thrum_test_support::macos_gpu_test! {
fn low_exposure_roof_shadow_in_mist_with_twice_the_slices() { mirror_mist::roof_shadow(1.0 / 1024.0, true); }
}
thrum_test_support::macos_gpu_test! {
fn high_exposure_roof_shadow_in_mist() { mirror_mist::roof_shadow(1.0 / 64.0, false); }
}
thrum_test_support::macos_gpu_test! {
fn high_exposure_roof_shadow_in_mist_with_twice_the_slices() { mirror_mist::roof_shadow(1.0 / 64.0, true); }
}
thrum_test_support::macos_gpu_test! {
fn low_exposure_far_panel() { prove(3000.0, 1.0 / 1024.0); }
}
thrum_test_support::macos_gpu_test! {
fn high_exposure_far_panel() { prove(3000.0, 1.0 / 64.0); }
}
