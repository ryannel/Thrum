// Four vertical profiles of one key share one integer texel. A compute
// invocation owns the entire word, including at the apron.
struct Fill {
    // Physical atlas origin, and the width and depth of the part with apron.
    atlas: vec4<u32>,
    // Wrapped interior origin in the level, first packed layer, and block count.
    part: vec4<u32>,
    // Air-frame window origin, previous origin (whose columns can be reused).
    window: vec4<i32>,
    // Number of columns per axis, full write flag, puff bin offset and row stride.
    grid: vec4<u32>,
    // X/Z window offset in voxels from the geometry origin, bottom and voxel spacing.
    metres: vec4<f32>,
    // Condensation base, fade length, bin width and vertical voxel spacing.
    puff: vec4<f32>,
    // Atlas width and height, whether reset writes both keys, and whether
    // this is a coarse level's per-key staging, which only the buffer holds.
    atlas_extent: vec4<u32>,
};
@group(0) @binding(0) var<storage, read> fills: array<Fill>;
@group(0) @binding(1) var<storage, read> geometry: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read_write> profiles: array<u32>;
@group(0) @binding(3) var profiles_tex: texture_storage_3d<rgba8unorm, write>;

fn wrap(value: vec2<i32>, extent: i32) -> vec2<i32> {
    return (value % extent + extent) % extent;
}

fn heap(column: vec2<f32>, lowest: f32, fill: Fill) -> vec4<f32> {
    let heights = lowest + vec4(0.0, 1.0, 2.0, 3.0) * fill.puff.w;
    let coarse = fill.atlas_extent.w != 0u;
    let voxel = vec2(fill.metres.w, fill.puff.w);
    let site = vec2<u32>(floor(column / fill.puff.z));
    let range = geometry[fill.grid.z + site.x + site.y * fill.grid.w];
    var profile = vec4<f32>(0.0);
    if HEAPED_PLUMES {
        let base = clamp((heights - fill.puff.x) / fill.puff.y, vec4(0.0), vec4(1.0));
        for (var lane = 0u; lane < range.y; lane++) {
            let index = geometry[range.x + lane / 4u][lane % 4u];
            let source = plume_column(column, index);
            if source.strength == 0.0 || source.bounds.x + source.bounds.y <= heights.x ||
                source.bounds.x > heights.w { continue; }
            var sampled: vec4<f32>;
            if coarse {
                sampled = vec4(plume_filtered(source, heights.x, voxel), plume_filtered(source, heights.y, voxel),
                    plume_filtered(source, heights.z, voxel), plume_filtered(source, heights.w, voxel));
            } else {
                sampled = vec4(plume_at(source, heights.x), plume_at(source, heights.y),
                    plume_at(source, heights.z), plume_at(source, heights.w));
            }
            profile = max(profile, source.strength * min(base, sampled));
        }
        return profile;
    }
    for (var lane = 0u; lane < range.y; lane++) {
        let index = geometry[range.x + lane / 4u][lane % 4u];
        let packed_sphere = geometry[index];
        let sphere = bitcast<vec4<f32>>(packed_sphere);
        let source = geometry[index + 1u];
        let strength = bitcast<f32>(source.x);
        let delta = (column - vec2<f32>(bitcast<vec2<i32>>(packed_sphere.xz))) -
            vec2<f32>(source.zw) / 65536.0;
        let horizontal = dot(delta, delta);
        let radius2 = sphere.w * sphere.w;
        if horizontal >= radius2 || sphere.y + sphere.w < heights.x ||
            sphere.y - sphere.w > heights.w { continue; }
        let vertical = heights - sphere.y;
        let distance = horizontal + vertical * vertical;
        let inside = radius2 - distance;
        let depth = min(heights - fill.puff.x, inside / (sphere.w + sqrt(distance)));
        profile = max(profile, strength * clamp(depth / fill.puff.y, vec4(0.0), vec4(1.0)));
    }
    return profile;
}

@compute @workgroup_size(8, 8)
fn fill_volume(@builtin(global_invocation_id) id: vec3<u32>) {
    let blocks = fills[0].part.w;
    let fill = fills[id.z / blocks];
    if any(id.xy >= fill.atlas.zw) { return; }
    let part = vec2<i32>(fill.part.xy);
    let extent = i32(fill.grid.x);
    let local = vec2<i32>(id.xy) - 1;
    let interior = clamp(local, vec2(0), vec2<i32>(fill.atlas.zw) - 3);
    let world = fill.window.xy + wrap(part + interior - fill.window.xy, extent) + local - interior;
    if fill.grid.y == 0u {
        let old = fill.window.zw + wrap(part + interior - fill.window.zw, extent) + local - interior;
        if all(world == old) { return; }
    }
    let column = (fill.metres.xy + vec2<f32>(world - fill.window.xy) + 0.5) * fill.metres.w;
    let block = id.z % blocks;
    let lowest = fill.metres.z + (f32(block * 4u) + 0.5) * fill.puff.w;
    let sample = heap(column, lowest, fill);
    let bytes = vec4<u32>(round(sample * 255.0));
    let packed = bytes.x | (bytes.y << 8u) | (bytes.z << 16u) | (bytes.w << 24u);
    let point = fill.atlas.xy + id.xy;
    let layer = fill.part.z + block;
    let index = point.x + fill.atlas_extent.x * (point.y + fill.atlas_extent.y * layer);
    profiles[index] = packed;
    if fill.atlas_extent.z != 0u {
        profiles[index + fill.atlas_extent.x * fill.atlas_extent.y * blocks] = packed;
    }
    if fill.atlas_extent.w != 0u { return; }
    let tex_val = vec4<f32>(bytes) * (1.0 / 255.0);
    textureStore(profiles_tex, vec3<i32>(i32(point.x), i32(point.y), i32(layer)), tex_val);
    if fill.atlas_extent.z != 0u {
        textureStore(profiles_tex, vec3<i32>(i32(point.x), i32(point.y), i32(layer + blocks)), tex_val);
    }
}

// Interleave a coarse level's staged keys, one voxel to a texel, so a reader
// takes every key in one filtered read. Each job is one part with its apron:
// the staging region holds blocks per key, and window.x is the first
// interleaved layer of the level.
@compute @workgroup_size(8, 8)
fn pack_volume(@builtin(global_invocation_id) id: vec3<u32>) {
    let blocks = fills[0].part.w;
    let job = fills[id.z / blocks];
    if any(id.xy >= job.atlas.zw) { return; }
    let block = id.z % blocks;
    let point = job.atlas.xy + id.xy;
    let plane = job.atlas_extent.x * job.atlas_extent.y;
    let column = point.x + job.atlas_extent.x * point.y;
    let a = profiles[column + plane * (job.part.z + block)];
    let b = profiles[column + plane * (job.part.z + blocks + block)];
    let c = profiles[column + plane * (job.part.z + 2u * blocks + block)];
    for (var lane = 0u; lane < 4u; lane++) {
        let shift = 8u * lane;
        let packed = ((a >> shift) & 255u) | (((b >> shift) & 255u) << 8u) | (((c >> shift) & 255u) << 16u);
        let layer = u32(job.window.x) + block * 4u + lane;
        profiles[column + plane * layer] = packed;
        textureStore(profiles_tex, vec3<i32>(i32(point.x), i32(point.y), i32(layer)), unpack4x8unorm(packed));
    }
}
