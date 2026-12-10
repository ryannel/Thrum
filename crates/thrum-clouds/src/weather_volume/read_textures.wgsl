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

// Every key of a coarse level's voxel shares one texel, and its heights are
// consecutive layers, so one trilinear read returns all keys.
fn weather_keys(atlas: vec2<i32>, first: u32, height: u32, y: f32, f: vec2<f32>) -> vec4<f32> {
    let width = f32(weather_volume.grid.x + 2u * weather_volume.grid.y);
    let depth = f32(weather_volume.grid.x + 2u * weather_volume.grid.z);
    let layers = f32(textureDimensions(weather_profiles_tex).z);
    let uv = (vec2<f32>(atlas) + f + 0.5) / vec2(width, depth);
    let w = (f32(first) + clamp(y, 0.0, f32(height - 1u)) + 0.5) / layers;
    return textureSampleLevel(weather_profiles_tex, noise_sampler, vec3(uv, w), 0.0);
}

// The far atlas stacks each mip level's profiles along its depth. Each
// level keeps a zero border, so trilinear reads stay inside the profile.
fn far_cloud_mip(cell: FarCloud, uv: vec3<f32>, mip: u32, delay: f32) -> f32 {
    let atlas = vec3<f32>(textureDimensions(far_profiles_tex));
    let side = f32(1u + (FAR_INTERVALS >> mip));
    let bases = array(0u, PLUME_SIDE, PLUME_SIDE + FAR_SIDE1, PLUME_SIDE + FAR_SIDE1 + FAR_SIDE2);
    let base = f32(bases[mip] * PLUME_PROFILE_COUNT) + f32(cell.profile) * side;
    let texel = uv * (side - 1.0) + 0.5;
    let at = vec3(texel.x / atlas.x, texel.z / atlas.y, (base + texel.y) / atlas.z);
    let raw = textureSampleLevel(far_profiles_tex, noise_sampler, at, 0.0).r;
    if raw <= 0.0 {
        return 0.0;
    }
    return plume_life(raw, uv.y, cell.age, delay);
}
