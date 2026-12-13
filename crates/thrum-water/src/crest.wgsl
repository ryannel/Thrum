// The crown lift is drawn only, so it is kept off the floating hulls the
// query answers for. It falls with distance from each hull over a band
// twice the lift's ceiling, so the drawn sheet ramps down gently instead
// of standing as a wall the mesh cannot resolve. Returns the weight and
// its gradient in world metres.
fn crest_contact(place: vec2<f32>, shape: CrestField) -> vec3<f32> {
    let band = max(6.0, 2.0 * shape.crown.y);
    var contact = vec3(0.0);
    for (var i = 0u; i < 16u; i++) {
        let hull = shape.hulls[i];
        if hull.z <= 0.0 { continue; }
        let offset = place - hull.xy;
        let distance = length(offset);
        let x = clamp((distance - hull.z) / band, 0.0, 1.0);
        let weight = 1.0 - x * x * (3.0 - 2.0 * x);
        if weight > contact.x {
            let rate = -6.0 * x * (1.0 - x) / band;
            contact = vec3(weight, rate * offset / max(distance, 1e-6));
        }
    }
    return contact;
}

fn crest_support(rest: vec2<f32>, depth: f32, gain: f32, shape: CrestField, contact: f32) -> f32 {
    if SURF_CACHE_ENABLED { return 0.0; }
    return crest_weight(rest, depth, gain, shape) * (1.0 - contact);
}

// Where resolved modes reinforce each other, lift the crown of the drawn
// wave. The smooth shoulder preserves slope continuity at onset and at the
// displacement ceiling. Return the lift and its derivative in metres.
fn crest_crown(height: f32, rest: vec2<f32>, row: SurfaceRow, depth: f32, shape: CrestField, support: f32, contact: f32, basin: bool) -> vec2<f32> {
    // Sheltered water has little or no long-wave gain. Shape its admitted
    // short fetch waves using that row's own height scale, with no long
    // harmonic. Keep the lift out of the shore and prepared surf.
    let sheltered = 1.0 - smoothstep(0.06, 0.30, row.gains.x);
    let rms = clamp(0.25 * length(row.gains * water.heights), 0.001, shape.crown.x);
    let local_rms = mix(shape.crown.x, rms, sheltered);
    // Metre-scale fetch waves can steepen in a much shallower column
    // than the offshore modes. Reach full support above two metres and
    // taper back through the swash without adding long-band energy.
    let local_rise = crest_weight(rest, 16.0 * depth, 1.0, shape);
    let lake_gale = smoothstep(0.5, 0.98, shape.anchor_gain.w);
    if basin {
        // Raise the locally resolved crests without injecting an offshore
        // phase. The full shoulder fits in a fetch wave's height range.
        let scale = 1.0 / (1.5 * local_rms);
        let x = clamp((height - 0.35 * local_rms) * scale, 0.0, 1.0);
        let lift = 2.0 * local_rms * local_rise * lake_gale * (1.0 - contact) * sheltered;
        return lift * vec2(x * x * (3.0 - 2.0 * x), 6.0 * x * (1.0 - x) * scale);
    }
    let local_support = mix(support, 0.84 * local_rise * lake_gale * (1.0 - contact), sheltered);
    // Lift still grows through exceptional crests, with a finite bound
    // and a continuous derivative as it grows out of the shoulder.
    let scale = 1.0 / (2.18 * local_rms);
    let x = max(0.0, (height - 0.30 * local_rms) * scale);
    return local_support * (local_rms / shape.crown.x) * shape.crown.y *
        open_crown_curve(x) * vec2(1.0, scale);
}

fn crest_shift(world: vec3<f32>, rest: vec2<f32>, row: SurfaceRow, level: f32, shape: CrestField, support: f32, contact: f32, basin: bool) -> vec3<f32> {
    if shape.anchor_gain.w == 0.0 || SURF_CACHE_ENABLED { return vec3(0.0); }
    let crown = crest_crown(world.y - level, rest, row, level - row.bed, shape, support, contact, basin);
    let group = 0.26 + 0.74 * crest_group(rest, shape).x;
    let lift = crown.x * mix(1.0, group, select(support, 0.0, basin));
    if support == 0.0 { return vec3(0.0, lift, 0.0); }
    return crest_harmonics(world.xz, rest, shape) * support + vec3(0.0, lift, 0.0);
}

fn crest_height_gradient(rest: vec2<f32>, height: f32, slope: vec2<f32>, row: SurfaceRow, shape: CrestField, support: f32, contact: f32, basin: bool) -> vec2<f32> {
    if shape.anchor_gain.w == 0.0 || SURF_CACHE_ENABLED { return vec2(0.0); }
    let lift = crest_crown(height, rest, row, row.level - row.bed, shape, support, contact, basin);
    let group = crest_group(rest, shape);
    let influence = 0.74 * select(support, 0.0, basin);
    let crown = lift.y * (1.0 - influence * (1.0 - group.x)) * slope
        + lift.x * influence * group.yz;
    if support == 0.0 { return crown; }
    let label = rest - shape.anchor_gain.xy;
    var extra = vec2(0.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        let theta = dot(mode.xy, label) + mode.z;
        let ridge = max(0.0, cos(theta));
        let square = ridge * ridge;
        extra -= 3.9 * mode.w * square * square * ridge * sin(theta) * mode.xy;
    }
    return extra * support + crown;
}
