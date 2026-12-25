fn flow_height(uv: vec2<f32>, layer: i32, lod: f32) -> f32 {
    return textureSampleLevel(cascades, periodic, uv, layer, lod).y
        + textureSampleLevel(cascades, periodic, uv, layer + 4, lod).z;
}

fn flow_height_rate(place: vec2<f32>, drift: vec2<f32>, scale: f32, layer: i32, lod: f32) -> vec4<f32> {
    let uv = place / scale;
    let height = flow_height(uv, layer, lod);
    let slope = textureSampleLevel(cascades, periodic, uv, layer + 1, lod).xy;
    let velocity = textureSampleLevel(cascades, periodic, uv, layer + 2, lod);
    let rate = velocity.y + velocity.w;
    // The field ages at a fixed rest coordinate. Carry its samples to their
    // current departure points before applying the Eulerian derivative.
    return vec4(height + water.cache[0].w * rate, rate - dot(slope, drift), slope.x, slope.y);
}

fn surface_flow(spacing: f32, row: SurfaceRow, motion: CascadeMotion) -> vec4<f32> {
    let gains = row.flow_gains;
    var result = vec4(0.0);
    for (var band = 0; band < 2; band++) {
        if gains[band] <= 0.0 { continue; }
        let scale = FLOW_PATCHES[band];
        let lod = clamp(log2(max(1.0, spacing * 256.0 / scale)), 0.0, 8.0);
        let layer = FLOW_FIRST + band * 5;
        let a = flow_height_rate(motion.departure, motion.drift, scale, layer, lod);
        var value = a;
        if motion.blend < 1.0 {
            let b = flow_height_rate(motion.second, motion.second_drift, scale, layer, lod);
            value = mix(b, a, motion.blend);
            value.y += motion.blend_rate * (a.x - b.x);
        }
        result += gains[band] * value;
    }
    return result;
}

// The height of `surface_flow` alone, at full detail. A field of this very frame has no rate to add.
fn surface_flow_height(row: SurfaceRow, motion: CascadeMotion) -> f32 {
    if water.cache[0].w != 0.0 { return surface_flow(0.0, row, motion).x; }
    var height = 0.0;
    for (var band = 0; band < 2; band++) {
        if row.flow_gains[band] <= 0.0 { continue; }
        let scale = FLOW_PATCHES[band];
        let layer = FLOW_FIRST + band * 5;
        var value = flow_height(motion.departure / scale, layer, 0.0);
        if motion.blend < 1.0 {
            value = mix(flow_height(motion.second / scale, layer, 0.0), value, motion.blend);
        }
        height += row.flow_gains[band] * value;
    }
    return height;
}
