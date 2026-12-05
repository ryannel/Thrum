fn foam_wave(point: vec2<f32>, gains: vec4<f32>, spacing: f32) -> FilteredWave {
    var wave = FilteredWave(0.0, vec3(1.0, 0.0, 1.0), vec2(0.0), vec2(0.0));
    for (var band = 0u; band < 4u; band++) {
        let gain = gains[band];
        if gain * water.heights[band] <= 0.0 { continue; }
        var surface: vec4<f32>;
        var derivative: vec4<f32>;
        var rate: vec4<f32>;
        var age: f32;
        if band == 0u {
            let radius = length(point - foam_settings.camera.xy);
            let level = u32(clamp(ceil(log2(max(1.0, radius / 62.0))),
                0.0, water.cache[1].w - 1.0));
            let uv = (point - water.cache[level].xy) / (128.0 * water.cache[level].z);
            let layer = i32(5u * level);
            surface = textureSampleLevel(long_field, bounded, uv, layer, 0.0);
            derivative = textureSampleLevel(long_field, bounded, uv, layer + 1, 0.0);
            rate = textureSampleLevel(long_field, bounded, uv, layer + 2, 0.0);
            age = water.long_covariance[0].w;
        } else {
            let length_m = water.lengths[band - 1u];
            let uv = point / length_m;
            let layer = i32(5u * (band - 1u));
            let lod = max(0.0, log2(128.0 * spacing / length_m));
            surface = textureSampleLevel(cascades, periodic, uv, layer, lod);
            derivative = textureSampleLevel(cascades, periodic, uv, layer + 1, lod);
            rate = textureSampleLevel(cascades, periodic, uv, layer + 2, lod);
            age = water.cache[4u + band].w;
        }
        wave.height += gain * (surface.y + rate.y * age);
        wave.horizontal += gain * (surface.xz + rate.xz * age);
        wave.differential += gain * vec3(derivative.zw, rate.w);
        wave.slope += gain * derivative.xy;
    }
    return wave;
}

