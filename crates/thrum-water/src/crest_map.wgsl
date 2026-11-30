fn crest_weight(rest: vec2<f32>, depth: f32, gain: f32, shape: CrestField) -> f32 {
    let dr = abs(rest - shape.anchor_gain.xy);
    return clamp(gain, 0.0, 1.0) * smoothstep(8.0, 32.0, depth) *
        (1.0 - smoothstep(120.0, 240.0, max(dr.x, dr.y)));
}

fn crest_map_differential(world: vec2<f32>, shape: CrestField, support: f32) -> vec3<f32> {
    if shape.anchor_gain.w == 0.0 || support == 0.0 { return vec3(1.0, 0.0, 1.0); }
    let xz = world - shape.anchor_gain.xy;
    var differential = vec3(1.0, 0.0, 1.0);
    for (var i = 0u; i < 8u; i++) {
        let mode = shape.modes[i];
        if mode.w == 0.0 { continue; }
        let theta = dot(mode.xy, xz) + mode.z;
        let change = -shape.anchor_gain.z * support * mode.w * cos(theta) / length(mode.xy);
        differential += change * vec3(mode.x * mode.x, mode.x * mode.y, mode.y * mode.y);
    }
    return differential;
}

fn crest_map_jacobian(world: vec2<f32>, shape: CrestField, support: f32) -> f32 {
    let d = crest_map_differential(world, shape, support);
    return d.x * d.z - d.y * d.y;
}
