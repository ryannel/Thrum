fn weather_threshold(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, detail_mean: f32, full: bool,
) -> f32 {
    if strength == 0.0 { return 0.0; }
    let coarse = 1.0 - textureSampleLevel(shape, noise,
        point * (1.45 / 6400.0) + vec3(phase.x, 0.0, phase.y), 0.0).r;
    var fine = detail_mean;
    if full {
        fine = 1.0 - textureSampleLevel(shape, noise,
            (point * (1.45 * 4.3) + vec3(811.0, 243.0, 1601.0)) / 6400.0
                + vec3(phase.z, 0.0, phase.w), 0.0).r;
    }
    return strength * (0.72 * coarse + 0.28 * fine);
}

// The heaped near and far readers use the same material for viewing and
// shading. Each uses its own ray footprint, including the integration step.
fn plume_threshold(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, footprint: f32,
) -> f32 {
    if strength == 0.0 { return 0.0; }
    let coarse = 1.0 - textureSampleLevel(shape, noise,
        point * (1.45 / 6400.0) + vec3(phase.x, 0.0, phase.y),
        erosion_mip(footprint, 50.0 / 1.45)).r;
    let fine = 1.0 - textureSampleLevel(shape, noise,
        (point * (1.45 * 4.3) + vec3(811.0, 243.0, 1601.0)) / 6400.0
            + vec3(phase.z, 0.0, phase.w),
        erosion_mip(footprint, 50.0 / (1.45 * 4.3))).r;
    return strength * (0.72 * coarse + 0.28 * fine);
}
