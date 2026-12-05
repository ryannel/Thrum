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

// Evaluate one fixed beat and its phase derivative.
fn crest_beat(theta: f32) -> vec2<f32> {
    let base = 0.5 + 0.5 * cos(theta);
    let square = base * base;
    return vec2(square * base, -1.5 * square * sin(theta));
}

// Return the lateral group weight and its gradient in rest coordinates.
fn crest_group(rest: vec2<f32>, shape: CrestField) -> vec3<f32> {
    let offset = rest - shape.anchor_gain.xy;
    let z_weight = shape.group.z;
    let k = shape.group.w;
    var group = vec3(0.0);
    if z_weight < 1.0 {
        let x = crest_beat(-k * offset.x + shape.group.x);
        group += (1.0 - z_weight) * vec3(x.x, -k * x.y, 0.0);
    }
    if z_weight > 0.0 {
        let z = crest_beat(k * offset.y + shape.group.y);
        group += z_weight * vec3(z.x, 0.0, k * z.y);
    }
    return group;
}

fn open_crown_curve(x: f32) -> vec2<f32> {
    let square = x * x;
    let fourth = square * square;
    let inverse = 1.0 / (1.0 + fourth);
    return vec2(1.0 - inverse, 4.0 * square * x * inverse * inverse);
}

fn crest_harmonics(world: vec2<f32>, rest: vec2<f32>, shape: CrestField) -> vec3<f32> {
    let xz = world - shape.anchor_gain.xy;
    let label = rest - shape.anchor_gain.xy;
    var shift = vec3(0.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        // Compose a contraction with the displaced world grid to preserve sheet orientation.
        let theta = dot(mode.xy, xz) + mode.z + CREST_FORWARD_PHASE;
        let forward = -shape.anchor_gain.z * mode.w * sin(theta) * normalize(mode.xy);
        // Higher harmonics reinforce the lip where oblique modes cross the ridge.
        let ridge = max(0.0, cos(dot(mode.xy, label) + mode.z));
        let high = ridge * ridge * ridge;
        let harmonic = mode.w * (0.65 * high * high - 0.08125);
        shift += vec3(forward.x, harmonic, forward.y);
    }
    return shift;
}
