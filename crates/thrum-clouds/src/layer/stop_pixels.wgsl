// Keep each 2×2 block's edge pixels on the same texel in trace and compose,
// including the final partial block of an odd render extent.
fn cloud_stop_offset(slot: u32) -> vec2<u32> {
    return vec2(slot % 2u, slot / 2u);
}

fn cloud_stop_slot(pixel: vec2<u32>) -> i32 {
    return i32(pixel.x % 2u + 2u * (pixel.y % 2u));
}

fn cloud_texel_uv(texel: vec2<u32>) -> vec2<f32> {
    return (vec2<f32>(texel) + 0.5) / vec2<f32>(cloud.active_extent);
}

fn cloud_ground_texel_uv(texel: vec2<u32>) -> vec2<f32> {
    let extent = vec2<f32>(cloud.render_extent);
    return min(vec2<f32>(texel * 2u + 1u), extent - 0.5) / extent;
}

// Invert the ground sample grid, including the centre of an odd edge block.
fn cloud_ground_grid(uv: vec2<f32>) -> vec2<f32> {
    let extent = vec2<f32>(cloud.render_extent);
    let grid = (uv * extent - 1.0) * 0.5;
    let last = vec2<f32>(cloud.active_extent) - 1.0;
    let odd_shift = vec2<f32>(cloud.render_extent % 2u) * 0.25;
    let previous = last - 1.0;
    return grid + clamp((grid - previous) / (1.0 - odd_shift), vec2(0.0), vec2(1.0)) * odd_shift;
}

fn cloud_block_depths(depth: texture_depth_2d, texel: vec2<u32>) -> vec4<f32> {
    var samples: vec4<f32>;
    for (var slot = 0u; slot < 4u; slot++) {
        let pixel = min(texel * 2u + cloud_stop_offset(slot), cloud.render_extent - 1u);
        samples[slot] = textureLoad(depth, vec2<i32>(pixel), 0);
    }
    return samples;
}

// Only a whole-ray stop can contribute to the sky's spatial or history filter.
fn cloud_sky_tap(field: texture_2d_array<f32>, metadata: texture_2d_array<f32>,
                 texel: vec2<i32>, weight: f32, total_weight: ptr<function, f32>,
                 moments: ptr<function, vec3<f32>>) -> vec4<f32> {
    let at = clamp(texel, vec2(0), vec2<i32>(cloud.active_extent) - 1);
    for (var slot = 0; slot < 4; slot++) {
        let front = textureLoad(metadata, at, slot, 0);
        // A block behind which no cloud was looked for has a negative front and an old transport.
        if front.w <= 0.0 && front.x >= 0.0 {
            let transport = textureLoad(field, at, slot, 0);
            let coverage = weight * (1.0 - transport.a);
            // A mixed block keeps its age in the whole part of this word, and an all-sky block in w.
            let reactive = select(front.z, fract(front.z), front.w == 0.0);
            *total_weight += weight;
            *moments += vec3(front.x * coverage, coverage, reactive * weight);
            return transport * weight;
        }
    }
    return vec4(0.0);
}

fn cloud_ground_sky(field: texture_2d_array<f32>, metadata: texture_2d_array<f32>,
                    uv: vec2<f32>, filtered_front: ptr<function, vec4<f32>>) -> vec4<f32> {
    let grid = cloud_ground_grid(uv);
    let base = vec2<i32>(floor(grid));
    let f = fract(grid);
    var weight = 0.0;
    var moments = vec3(0.0);
    let a = cloud_sky_tap(field, metadata, base, (1.0 - f.x) * (1.0 - f.y), &weight, &moments);
    let b = cloud_sky_tap(field, metadata, base + vec2(1, 0), f.x * (1.0 - f.y), &weight, &moments);
    let c = cloud_sky_tap(field, metadata, base + vec2(0, 1), (1.0 - f.x) * f.y, &weight, &moments);
    let d = cloud_sky_tap(field, metadata, base + vec2(1), f.x * f.y, &weight, &moments);
    // Match the footprint of motion and reactivity to the filtered sky
    // colour. Clear rays contribute transport but have no cloud front.
    let support = max(weight, 1e-8);
    *filtered_front = vec4(moments.x / max(moments.y, 1e-8), moments.yz / support, 0.0);
    // The caller uses its fresh opacity if no history tap was eligible.
    return select(vec4(0.0, 0.0, 0.0, -1.0), (a + b + c + d) / support, weight > 0.0);
}
