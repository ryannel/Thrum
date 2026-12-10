fn weather_smooth(x: f32) -> f32 {
    let t = clamp(x, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Integral of the cubic edge ramp from its clear end to height h.
fn cloud_fade_integral(h: f32, width: f32) -> f32 {
    let t = clamp(h / width, 0.0, 1.0);
    return width * t * t * t * (1.0 - 0.5 * t) + max(0.0, h - width);
}

fn weather_column_form(base: f32, depth: f32, peak: f32, fades: vec2<f32>, y: f32) -> vec4<f32> {
    if depth <= 0.0 || y <= base || y >= base + depth || peak <= 0.0 { return vec4(0.0); }
    let h = (y - base) / depth;
    let integral = 1.0 - (fades.x + fades.y) * 0.5;
    let vertical = weather_smooth(h / fades.x) * weather_smooth((1.0 - h) / fades.y);
    let above = clamp((cloud_fade_integral(1.0 - h, fades.y)
        - max(0.0, 0.5 * fades.x - cloud_fade_integral(h, fades.x))) / integral, 0.0, 1.0);
    let tau = peak * depth * integral;
    return vec4(peak * vertical, tau * above, tau * (1.0 - above), h);
}

fn procedural_density(
    point: vec3<f32>, footprint: f32, windows: array<vec4<f32>, 4>,
    shape: texture_3d<f32>, noise: sampler, uv: vec3<f32>, bank: vec4<f32>,
    erosion: f32, detail: f32, volume_offset: vec2<f32>, thresholds: vec2<f32>,
) -> vec4<f32> {
    let local_volumes = weather_volume.far_index.x != 0u;
    let volume_point = point + vec3(volume_offset.x, 0.0, volume_offset.y);
    let heap = weather_heaped(volume_point, thresholds);
    var deck = vec4(0.0);
    var far = vec4(0.0);
    var remaining = 1.0;
    var bank_form = vec3(0.0);
    var have_bank_form = false;
    if local_volumes {
        if heap.y < 1.0 && weather_formation_walk() {
            far.x = weather_far_heaped(volume_point, footprint, thresholds);
        }
        if !weather_may_have_deck(point.y, bank.w) {
            return vec4(heap.x + far.x * (1.0 - heap.y), 0.0, 0.0, 0.0);
        }
    }
    var shape_value = 1.0;
    if erosion > 0.0 {
        shape_value = textureSampleLevel(shape, noise, uv, erosion_mip(footprint, 50.0)).r;
    }
    for (var level = 0; level < 4; level++) {
        let m = windows[level];
        let coordinate = (point.xz - m.xy) / m.z;
        let edge = min(coordinate, vec2(m.w) - coordinate);
        let weight = weather_smooth(min(edge.x, edge.y) / (m.w * 0.15));
        if weight == 0.0 { continue; }
        let position = coordinate - 0.5;
        let size = vec2<i32>(textureDimensions(columns));
        let lo = vec2<i32>(floor(position));
        let f = fract(position);
        for (var i = 0u; i < 4u; i++) {
            let offset = vec2(i & 1u, i >> 1u);
            let factors = select(vec2(1.0) - f, f, offset != vec2(0u));
            let tap = weight * remaining * factors.x * factors.y;
            if tap <= 0.0 { continue; }
            let at = clamp(lo + vec2<i32>(offset), vec2(0), size - 1);
            let c = textureLoad(columns, at, level, 0);
            let parameters = textureLoad(optical, at, level + 8, 0);
            let o = textureLoad(optical, at, level, 0);
            let parts = textureLoad(optical, at, level + 4, 0);
            var d = weather_column_form(c.x, parts.x, parts.y * parameters.x, o.zw, point.y);
            if erosion > 0.0 && d.x > 0.0 {
                d.x = cloud_erode(d.x, parameters.x, erosion, shape_value, detail);
                let bank_weight = cloud_bank_weight(parameters.y);
                if d.x > 0.0 && bank_weight > 0.0 {
                    if !have_bank_form {
                        bank_form = cloud_bank_form(shape, noise, point, uv, bank, footprint);
                        have_bank_form = true;
                    }
                    d.x *= cloud_bank_shape(bank_form, d.w, bank_weight);
                }
            }
            deck += tap * d;
            let depth = parts.z - c.x;
            if !local_volumes && parts.w > 0.0 && depth > 0.0 {
                let peak = parts.w / (depth * (1.0 - (o.z + o.w) * 0.5));
                var heap = weather_column_form(c.x, depth, peak, o.zw, point.y);
                if erosion > 0.0 && heap.x > 0.0 && parameters.x > 0.0 {
                    heap.x = cloud_erode(heap.x, parameters.x, erosion, shape_value, detail);
                }
                far += tap * heap;
            }
        }
        remaining *= 1.0 - weight;
        if remaining <= 0.0 { break; }
    }
    // The local reader uses the last channel to distinguish the sheet's
    // extinction from the heaped material at the same sample.
    return vec4(max(deck.x, heap.x + far.x * (1.0 - heap.y)), deck.yz + far.yz,
        select(deck.w, deck.x, local_volumes));
}
