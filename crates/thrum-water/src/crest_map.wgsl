fn crest_weight(rest: vec2<f32>, depth: f32, gain: f32, shape: CrestField) -> f32 {
    let dr = abs(rest - shape.anchor_gain.xy);
    return clamp(gain, 0.0, 1.0) * smoothstep(8.0, 32.0, depth) *
        (1.0 - smoothstep(120.0, 240.0, max(dr.x, dr.y)));
}

// Compress the forward shoulder of each moving ridge. The same phase
// feeds the drawn map and the determinant used for whitewater birth.
const CREST_FORWARD_PHASE: f32 = -0.26;

fn crest_map_differential(world: vec2<f32>, shape: CrestField, support: f32) -> vec3<f32> {
    if shape.anchor_gain.w == 0.0 || support == 0.0 { return vec3(1.0, 0.0, 1.0); }
    let xz = world - shape.anchor_gain.xy;
    var differential = vec3(1.0, 0.0, 1.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        let theta = dot(mode.xy, xz) + mode.z + CREST_FORWARD_PHASE;
        let change = -shape.anchor_gain.z * support * mode.w * cos(theta) / length(mode.xy);
        differential += change * vec3(mode.x * mode.x, mode.x * mode.y, mode.y * mode.y);
    }
    return differential;
}

fn crest_map_jacobian(world: vec2<f32>, shape: CrestField, support: f32) -> f32 {
    let d = crest_map_differential(world, shape, support);
    return d.x * d.z - d.y * d.y;
}

// Return the lateral group weight and its gradient in rest coordinates.
fn crest_group(rest: vec2<f32>, shape: CrestField) -> vec3<f32> {
    let theta = dot(rest - shape.anchor_gain.xy, shape.group.xy) + shape.group.z;
    let base = 0.5 + 0.5 * cos(theta);
    let square = base * base;
    return vec3(square * base, -1.5 * square * sin(theta) * shape.group.xy);
}
