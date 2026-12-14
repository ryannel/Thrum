use super::*;
#[cfg(not(target_arch = "wasm32"))]
mod history;
mod sun;

#[test]
fn weather_lapse_rejects_stale_refresh_phases() {
    assert!(weather_history_current(0.0, 4));
    assert!(weather_history_current(1.0 / 30.0, 2));
    assert!(!weather_history_current(60.0 / 30.0, 2));
}

#[test]
fn sparse_view_admission_uses_layer_pixels() {
    let projection =
        glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1);
    let extent = [960, 540];
    let moved = |view: Mat4, camera: Vec3| {
        view_crosses_refresh_block((projection * view).inverse(), projection, camera, extent, 2)
    };
    assert!(!moved(Mat4::IDENTITY, Vec3::ZERO));
    assert!(!moved(Mat4::from_rotation_y(0.0001), Vec3::ZERO));
    assert!(moved(Mat4::from_rotation_y(0.03), Vec3::ZERO));
    assert!(!moved(Mat4::from_translation(-Vec3::X), Vec3::X));
}

#[test]
fn shader_record_matches_rust_offsets() {
    thrum_test_support::records::named(
        "cloud layer parameters",
        include_str!("params.wgsl"),
        &[thrum_test_support::record!(
            Uniform as "CloudParams",
            weather,
            physical,
            erosion,
            scattering,
            drift,
            heights,
            light_samples,
            sun_angular_radius,
            render_extent,
            temporal,
            noise,
            bank_noise,
            density_profile,
            per_pixel_stops,
            sparse_stops,
            active_extent,
            sample_cap,
            field_overlay,
            inverse_raster,
            previous_raster,
            volume,
            puff_noise,
            previous_camera
        )],
    );
}

#[test]
fn trace_shader_variants_validate_and_omit_dead_entry_points() {
    use wgpu::naga;
    const ENV_STUB: &str = r"
const PI: f32 = 3.14159265;
struct AtmosphereStub {
    camera_altitude: vec4<f32>,
    sun_lux: vec4<f32>,
}
struct AerialStub {
    transmission: vec3<f32>,
    scatter: vec3<f32>,
}
@group(0) @binding(0) var<uniform> atmosphere: AtmosphereStub;
fn environment_storage_scale() -> f32 { return 1.0; }
fn environment_sky_radiance(dir: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
fn environment_aerial(world: vec3<f32>, uv: vec2<f32>) -> AerialStub {
    return AerialStub(vec3(1.0), vec3(0.0));
}
fn sun_irradiance(world: vec3<f32>) -> vec3<f32> { return vec3(1.0); }
";
    let cases = [
        // Centre + shapes + plumes + no coarse + no light cache + no sparse trace
        (Stops::Centre, true, true, false, false, true, false),
        // SparseSky + stride 1 + plumes + no coarse + no light cache + no sparse trace
        (Stops::SparseSky, false, true, false, false, true, false),
        // SparseSky + stride 1 + plumes + coarse + light cache + no sparse trace
        (Stops::SparseSky, false, true, true, false, true, true),
        // SparseSky + stride > 1 + plumes + coarse + light cache + sparse trace
        (Stops::SparseSky, false, true, true, true, true, true),
        // SparseSky + stride > 1 + portable buffers + no coarse + no light cache + sparse trace
        (Stops::SparseSky, false, false, false, true, true, false),
        // PerPixel + plumes + coarse + no light cache + no sparse trace
        (Stops::PerPixel, false, true, false, false, true, true),
        // Centre + puffs (local_volumes = false)
        (Stops::Centre, false, false, false, false, false, false),
    ];
    for (
        stops,
        shapes,
        use_textures,
        light_cache_enabled,
        compile_sparse_trace,
        local_volumes,
        has_coarse,
    ) in cases
    {
        let source = crate::weather_volume::key_shader(
            prepare::trace_shader_source(
                ENV_STUB,
                shapes,
                stops,
                use_textures,
                light_cache_enabled,
                4,
                compile_sparse_trace,
            ),
            local_volumes,
            has_coarse,
        );
        let module = naga::front::wgsl::parse_str(&source).expect("parse trace WGSL");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("validate trace WGSL");
        let entries: Vec<&str> = module
            .entry_points
            .iter()
            .map(|ep| ep.name.as_str())
            .collect();
        assert!(entries.contains(&"trace"), "trace always present");
        assert!(
            !entries.contains(&"fill_light_cache"),
            "fill_light_cache compiles in its own module outside trace"
        );
        assert_eq!(
            entries.contains(&"trace_sky"),
            compile_sparse_trace,
            "trace_sky matches compile_sparse_trace"
        );
        assert_eq!(
            entries.contains(&"trace_surface"),
            compile_sparse_trace,
            "trace_surface matches compile_sparse_trace"
        );
    }
    for use_textures in [false, true] {
        let source = crate::weather_volume::key_shader(
            prepare::fill_light_shader_source(ENV_STUB, use_textures, 4),
            true,
            true,
        );
        let module = naga::front::wgsl::parse_str(&source).expect("parse fill_light WGSL");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("validate fill_light WGSL");
        let entries: Vec<&str> = module
            .entry_points
            .iter()
            .map(|ep| ep.name.as_str())
            .collect();
        assert_eq!(entries, vec!["fill_light_cache"]);
    }
}
