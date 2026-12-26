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

// Multi-scale air-frame Worley billow heights (broad, medium, fine) captured
// from the view sample's existing `shape_noise` fetch without an extra read.
var<private> cloud_sample_billow: vec3<f32> = vec3(0.5);

// The threshold that a plume's profile must beat at a point `height` metres above its base, and the
// share of its water condensed there. Each reader filters by its own ray's footprint, including its
// integration step. A light probe reads the noise once and leaves the finest billows out, and so does a
// sample whose profiles, from `held.x` to `held.y`, are clear or solid whatever those billows are.
fn plume_thresholds(
    point: vec3<f32>, height: f32, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, footprint: f32, fine: bool, held: vec2<f32>,
) -> vec2<f32> {
    let condensed = plume_base_share(height);
    if strength == 0.0 { return vec2(0.0, condensed); }
    let texel = HEAPED_TEXEL / HEAPED_COARSE_SCALE;
    let octaves = textureSampleLevel(shape, noise,
        point * (HEAPED_COARSE_SCALE / HEAPED_PERIOD) + vec3(phase.x, 0.0, phase.y),
        erosion_mip(footprint, texel)).agb;
    cloud_sample_billow = octaves;
    var domes = plume_domes(octaves);
    // The finer read's broad billows are 16 of its texels across. Let it go before they alias.
    let finer = footprint * PLUME_FINE_STRETCH / texel;
    let share = 1.0 - smoothstep(4.0, 9.0, finer);
    let raised = strength * plume_foot(height);
    var undecided = fine && share > 0.0;
    if undecided {
        let low = raised * plume_crease(vec3(domes.xy, mix(domes.z, PLUME_DOME_MOST, share)));
        let high = raised * plume_crease(vec3(domes.xy, mix(domes.z, PLUME_DOME_LEAST, share)));
        undecided = held.y > low && held.x < high + PLUME_EDGE.x;
    }
    if undecided {
        let frayed = plume_domes(textureSampleLevel(shape, noise,
            (point * (HEAPED_COARSE_SCALE * PLUME_FINE_STRETCH) + HEAPED_FINE_OFFSET) / HEAPED_PERIOD
                + vec3(phase.z, 0.0, phase.w), log2(max(1.0, finer))).agb);
        domes.z = mix(domes.z, dot(PLUME_FRAY, frayed.xy), share);
    }
    return vec2(raised * plume_crease(domes), condensed);
}
