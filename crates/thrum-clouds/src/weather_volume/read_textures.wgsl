fn weather_key(atlas: vec2<i32>, first: u32, height: u32, y: f32, f: vec2<f32>) -> f32 {
    let width = f32(weather_volume.grid.x + 2u * weather_volume.grid.y);
    let depth = f32(weather_volume.grid.x + 2u * weather_volume.grid.z);
    let layers = f32(textureDimensions(weather_profiles_tex).z);
    let uv = (vec2<f32>(atlas) + f + 0.5) / vec2(width, depth);
    let sample_y = clamp(y, 0.0, f32(height - 1u));
    let lo = u32(floor(sample_y));
    let hi = min(lo + 1u, height - 1u);
    let b_lo = lo / 4u;
    let b_hi = hi / 4u;
    let w_lo = (f32(first + b_lo) + 0.5) / layers;
    let v_lo = textureSampleLevel(weather_profiles_tex, noise_sampler, vec3(uv, w_lo), 0.0);
    let c_lo = v_lo[lo & 3u];
    var c_hi = v_lo[hi & 3u];
    if b_hi != b_lo {
        let w_hi = (f32(first + b_hi) + 0.5) / layers;
        let v_hi = textureSampleLevel(weather_profiles_tex, noise_sampler, vec3(uv, w_hi), 0.0);
        c_hi = v_hi[hi & 3u];
    }
    return mix(c_lo, c_hi, fract(sample_y));
}

fn far_cloud_mip(cell: FarCloud, uv: vec3<f32>, mip: u32, delay: f32) -> f32 {
    let side = f32(PLUME_SIDE);
    let total_z = f32(PLUME_SIDE * PLUME_PROFILE_COUNT);
    let u = (uv.x * (side - 1.0) + 0.5) / side;
    let v = (uv.z * (side - 1.0) + 0.5) / side;
    let w = (f32(cell.profile * PLUME_SIDE) + uv.y * (side - 1.0) + 0.5) / total_z;
    let raw = textureSampleLevel(far_profiles_tex, noise_sampler, vec3(u, v, w), 0.0).r;
    if raw <= 0.0 {
        return 0.0;
    }
    return plume_life(raw, uv.y, cell.age, delay);
}
