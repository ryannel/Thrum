fn weather_voxel(atlas: vec2<i32>, first: u32, y: u32) -> f32 {
    let width = weather_volume.grid.x + 2u * weather_volume.grid.y;
    let depth = weather_volume.grid.x + 2u * weather_volume.grid.z;
    let value = weather_profiles[u32(atlas.x) + width * (u32(atlas.y) + depth * (first + y / 4u))];
    return f32((value >> (8u * (y % 4u))) & 255u) / 255.0;
}

fn weather_key(atlas: vec2<i32>, first: u32, height: u32, y: f32, f: vec2<f32>) -> f32 {
    let sample_y = clamp(y, 0.0, f32(height - 1u));
    let lo = u32(floor(sample_y));
    let hi = min(lo + 1u, height - 1u);
    var corners = vec4<f32>(0.0);
    for (var corner = 0u; corner < 4u; corner++) {
        let point = atlas + vec2<i32>(i32(corner & 1u), i32(corner >> 1u));
        corners[corner] = mix(weather_voxel(point, first, lo), weather_voxel(point, first, hi), fract(sample_y));
    }
    return mix(mix(corners.x, corners.y, f.x), mix(corners.z, corners.w, f.x), f.y);
}

// Every key of a coarse level's voxel shares one word, and its heights are
// consecutive layers. One trilinear read of eight words returns all keys.
fn weather_keys(atlas: vec2<i32>, first: u32, height: u32, y: f32, f: vec2<f32>) -> vec4<f32> {
    let width = weather_volume.grid.x + 2u * weather_volume.grid.y;
    let depth = weather_volume.grid.x + 2u * weather_volume.grid.z;
    let sample_y = clamp(y, 0.0, f32(height - 1u));
    let lo = u32(floor(sample_y));
    let hi = min(lo + 1u, height - 1u);
    var corners: array<vec4<f32>, 4>;
    for (var corner = 0u; corner < 4u; corner++) {
        let point = vec2<u32>(atlas + vec2<i32>(i32(corner & 1u), i32(corner >> 1u)));
        let column = point.x + width * point.y;
        let low = unpack4x8unorm(weather_profiles[column + width * depth * (first + lo)]);
        let high = unpack4x8unorm(weather_profiles[column + width * depth * (first + hi)]);
        corners[corner] = mix(low, high, fract(sample_y));
    }
    return mix(mix(corners[0], corners[1], f.x), mix(corners[2], corners[3], f.x), f.y);
}

fn far_cloud_byte(profile: u32, offset: u32) -> f32 {
    let address = profile * (FAR_L0 + FAR_L1 + FAR_L2 + FAR_L3) + offset;
    let word = weather_volume.far_words[weather_volume.far_words[0].x + address / 16u][address / 4u % 4u];
    return f32((word >> (8u * (address % 4u))) & 255u) * (1.0 / 255.0);
}

fn far_cloud_mip(cell: FarCloud, uv: vec3<f32>, mip: u32, delay: f32) -> f32 {
    let profile = cell.profile;
    let brick = min(vec3<u32>(4.0 * uv), vec3(3u));
    let bit = brick.x + 4u * brick.z + 16u * brick.y;
    let mask = weather_volume.far_words[weather_volume.far_words[0].y + 2u * profile + mip / 2u];
    if (mask[2u * (mip % 2u) + bit / 32u] & (1u << (bit % 32u))) == 0u {
        return 0.0;
    }
    let side = 1u + (FAR_INTERVALS >> mip);
    let first = select(0u, FAR_L0, mip >= 1u)
        + select(0u, FAR_L1, mip >= 2u) + select(0u, FAR_L2, mip == 3u);
    let p = uv * f32(side - 1u);
    let lo = min(vec3<u32>(p), vec3(side - 2u));
    let f = p - vec3<f32>(lo);
    let offset = first + lo.x + side * (lo.z + side * lo.y);
    let slab = side * side;
    let low = mix(
        mix(far_cloud_byte(profile, offset), far_cloud_byte(profile, offset + 1u), f.x),
        mix(far_cloud_byte(profile, offset + side), far_cloud_byte(profile, offset + side + 1u), f.x), f.z);
    let high = mix(
        mix(far_cloud_byte(profile, offset + slab), far_cloud_byte(profile, offset + slab + 1u), f.x),
        mix(far_cloud_byte(profile, offset + slab + side), far_cloud_byte(profile, offset + slab + side + 1u), f.x), f.z);
    let step = 1.0 / f32(side - 1u);
    return mix(plume_life(low, f32(lo.y) * step, cell.age, delay),
        plume_life(high, f32(lo.y + 1u) * step, cell.age, delay), f.y);
}
