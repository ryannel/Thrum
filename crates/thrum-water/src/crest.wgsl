fn crest_support(rest: vec2<f32>, row: SurfaceRow, shape: CrestField) -> f32 {
    if SURF_CACHE_ENABLED { return 0.0; }
    return crest_weight(rest, row.level - row.bed, row.gains.x, shape);
}

fn crest_shift(world: vec3<f32>, rest: vec2<f32>, row: SurfaceRow, shape: CrestField) -> vec3<f32> {
    let support = crest_support(rest, row, shape);
    if shape.anchor_gain.w == 0.0 || support == 0.0 { return vec3(0.0); }
    let xz = world.xz - shape.anchor_gain.xy;
    let label = rest - shape.anchor_gain.xy;
    var shift = vec3(0.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        // Compose a contraction with the displaced world grid. This keeps
        // the existing sheet orientation even at the tightest ridge.
        let theta = dot(mode.xy, xz) + mode.z;
        let forward = -shape.anchor_gain.z * mode.w * sin(theta) * normalize(mode.xy);
        let harmonic = 0.24 * mode.w * cos(2.0 * (dot(mode.xy, label) + mode.z));
        shift += vec3(forward.x, harmonic, forward.y);
    }
    return shift * support;
}

fn crest_height_gradient(rest: vec2<f32>, shape: CrestField, support: f32) -> vec2<f32> {
    if shape.anchor_gain.w == 0.0 || support == 0.0 { return vec2(0.0); }
    let label = rest - shape.anchor_gain.xy;
    var slope = vec2(0.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        let twice = 2.0 * (dot(mode.xy, label) + mode.z);
        slope -= 0.48 * mode.w * sin(twice) * mode.xy;
    }
    return slope * support;
}
