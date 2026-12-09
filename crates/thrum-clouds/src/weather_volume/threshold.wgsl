fn weather_threshold(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, detail_mean: f32, full: bool,
) -> f32 {
    if strength == 0.0 { return 0.0; }
    let coarse = 1.0 - textureSampleLevel(shape, noise,
        point * (HEAPED_COARSE_SCALE / HEAPED_PERIOD) + vec3(phase.x, 0.0, phase.y), 0.0).r;
    var fine = detail_mean;
    if full {
        fine = 1.0 - textureSampleLevel(shape, noise,
            (point * (HEAPED_COARSE_SCALE * PUFF_FINE_STRETCH) + HEAPED_FINE_OFFSET) / HEAPED_PERIOD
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
        point * (HEAPED_COARSE_SCALE / HEAPED_PERIOD) + vec3(phase.x, 0.0, phase.y),
        erosion_mip(footprint, HEAPED_TEXEL / HEAPED_COARSE_SCALE)).r;
    // Break the weak outer shell into small, vertically stretched frays
    // without stamping the same detail onto the dense body. Use the
    // shortest scale for filtering both the view ray and Sun ray samples.
    let stretched = (point * (HEAPED_COARSE_SCALE * PLUME_FINE_STRETCH) + HEAPED_FINE_OFFSET)
        / HEAPED_PERIOD;
    let fine_texel = HEAPED_TEXEL / (HEAPED_COARSE_SCALE * max(PLUME_FINE_STRETCH.x, PLUME_FINE_STRETCH.z));
    // Fade vertically-stretched fine noise out before it aliases past the
    // per-pixel angular footprint (Nyquist ~2 fine texels), keeping thin
    // mid-distance wings joined without vertical stipple on un-reconstructed layers.
    let fine_weight = 1.0 - smoothstep(1.5, 3.2, footprint / fine_texel);
    var fine = 0.5;
    if fine_weight > 0.0 {
        let detail = 1.0 - textureSampleLevel(shape, noise,
            stretched + vec3(phase.z, 0.0, phase.w), erosion_mip(footprint, fine_texel)).r;
        fine = mix(fine, detail, fine_weight);
    }
    let edge = 0.49 * coarse + 0.75 * fine - 0.16;
    return strength * clamp(edge, 0.0, 1.0);
}

// Both values are in normalized profile space. Readers need the mean
// as well as the sampled threshold to keep weak fringes coherent.
fn plume_thresholds(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, footprint: f32,
) -> vec2<f32> {
    return vec2(plume_threshold(point, shape, noise, phase, strength, footprint),
        PLUME_THRESHOLD_MEAN * strength);
}

// Lightweight coarse-only threshold for secondary light probes: one shape fetch,
// keeping the fine octave at its 0.5 mean.
fn plume_coarse_thresholds(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, footprint: f32,
) -> vec2<f32> {
    if strength == 0.0 { return vec2(0.0); }
    let coarse = 1.0 - textureSampleLevel(shape, noise,
        point * (HEAPED_COARSE_SCALE / HEAPED_PERIOD) + vec3(phase.x, 0.0, phase.y),
        erosion_mip(footprint, HEAPED_TEXEL / HEAPED_COARSE_SCALE)).r;
    let edge = 0.49 * coarse + 0.215;
    return vec2(strength * clamp(edge, 0.0, 1.0), PLUME_THRESHOLD_MEAN * strength);
}
