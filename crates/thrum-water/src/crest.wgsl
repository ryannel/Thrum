fn crest_support(rest: vec2<f32>, row: SurfaceRow, shape: CrestField) -> f32 {
    if SURF_CACHE_ENABLED { return 0.0; }
    let hull_contact = smoothstep(0.02, 0.10, abs(wake_at(rest, 0.0).x));
    return crest_weight(rest, row.level - row.bed, row.gains.x, shape) * (1.0 - hull_contact);
}

// Where resolved modes reinforce each other, lift the crown of the drawn
// wave. The smooth shoulder preserves slope continuity at onset and at the
// displacement ceiling. Return the lift and its derivative in metres.
fn crest_crown(height: f32, rest: vec2<f32>, row: SurfaceRow, shape: CrestField, support: f32, basin: bool) -> vec2<f32> {
    // Sheltered water has little or no long-wave gain. Shape its admitted
    // short fetch waves using that row's own height scale, with no long
    // harmonic. Keep the lift out of the shore and prepared surf.
    let sheltered = 1.0 - smoothstep(0.06, 0.30, row.gains.x);
    let rms = clamp(0.25 * length(row.gains * water.heights), 0.001, shape.crown.x);
    let local_rms = mix(shape.crown.x, rms, sheltered);
    // Metre-scale fetch waves can steepen in a much shallower column
    // than the offshore modes. Reach full support above two metres and
    // taper back through the swash without adding long-band energy.
    let local_rise = crest_weight(rest, 16.0 * (row.level - row.bed), 1.0, shape);
    let hull_contact = smoothstep(0.02, 0.10, abs(wake_at(rest, 0.0).x));
    let lake_gale = smoothstep(0.5, 0.98, shape.anchor_gain.w);
    if basin {
        // Raise the locally resolved crests without injecting an offshore
        // phase. The full shoulder fits in a fetch wave's height range.
        let scale = 1.0 / (1.5 * local_rms);
        let x = clamp((height - 0.35 * local_rms) * scale, 0.0, 1.0);
        let lift = 2.0 * local_rms * local_rise * lake_gale * (1.0 - hull_contact) * sheltered;
        return lift * vec2(x * x * (3.0 - 2.0 * x), 6.0 * x * (1.0 - x) * scale);
    }
    let local_support = mix(support, 0.84 * local_rise * lake_gale * (1.0 - hull_contact), sheltered);
    let scale = 1.0 / (2.05 * local_rms);
    let x = clamp((height - 0.30 * local_rms) * scale, 0.0, 1.0);
    let rise = x * x * (3.0 - 2.0 * x);
    return local_support * (local_rms / shape.crown.x) * shape.crown.y *
        vec2(rise * rise, 12.0 * rise * x * (1.0 - x) * scale);
}

fn crest_shift(world: vec3<f32>, rest: vec2<f32>, row: SurfaceRow, level: f32, shape: CrestField, basin: bool) -> vec3<f32> {
    let support = crest_support(rest, row, shape);
    if shape.anchor_gain.w == 0.0 || SURF_CACHE_ENABLED { return vec3(0.0); }
    let lift = crest_crown(world.y - level, rest, row, shape, support, basin).x;
    if support == 0.0 { return vec3(0.0, lift, 0.0); }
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
    return shift * support + vec3(0.0, lift, 0.0);
}

fn crest_height_gradient(rest: vec2<f32>, height: f32, slope: vec2<f32>, row: SurfaceRow, shape: CrestField, support: f32, basin: bool) -> vec2<f32> {
    if shape.anchor_gain.w == 0.0 || SURF_CACHE_ENABLED { return vec2(0.0); }
    let crown = crest_crown(height, rest, row, shape, support, basin).y * slope;
    if support == 0.0 { return crown; }
    let label = rest - shape.anchor_gain.xy;
    var extra = vec2(0.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        let twice = 2.0 * (dot(mode.xy, label) + mode.z);
        extra -= 0.48 * mode.w * sin(twice) * mode.xy;
    }
    return extra * support + crown;
}
