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
    // Atlas width and height, and whether reset writes both keys.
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
    let site = vec2<u32>(floor(column / fill.puff.z));
    let range = geometry[fill.grid.z + site.x + site.y * fill.grid.w];
    var profile = vec4<f32>(0.0);
    if HEAPED_PLUMES {
        // The base is level and the reader cuts it there. Carry the profile one voxel
        // below it, so that no filter fades it first.
        for (var lane = 0u; lane < range.y; lane++) {
            let index = geometry[range.x + lane / 4u][lane % 4u];
            let source = plume_column(column, index);
            if source.strength == 0.0 || source.bounds.x + source.bounds.y <= heights.x ||
                source.bounds.x >= heights.w + fill.puff.w { continue; }
            let above = select(heights, max(heights, vec4(source.bounds.x)),
                heights > vec4(source.bounds.x - fill.puff.w));
            profile = max(profile, vec4(plume_at(source, above.x), plume_at(source, above.y),
                plume_at(source, above.z), plume_at(source, above.w)));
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
    let tex_val = vec4<f32>(bytes) * (1.0 / 255.0);
    textureStore(profiles_tex, vec3<i32>(i32(point.x), i32(point.y), i32(layer)), tex_val);
    if fill.atlas_extent.z != 0u {
        textureStore(profiles_tex, vec3<i32>(i32(point.x), i32(point.y), i32(layer + blocks)), tex_val);
    }
}

// A sparse coarse level's fill inputs: the formation region's origin in
// nodes and the window in bricks; voxel sizes, bottom and condensation fade;
// for each key slot its formation offset, bin stride, bin width and
// condensation base; and the pool's first layer, row length and atlas size.
struct CoarseFill {
    origin: vec4<i32>,
    metres: vec4<f32>,
    sources: array<vec4<u32>, 3>,
    pool: vec4<u32>,
};
@group(0) @binding(4) var<storage, read> coarse_fills: array<CoarseFill>;
// The first word holds the job count. Each job is a slot, the level with its
// key mask and brick height, and the brick's world column.
@group(0) @binding(5) var<storage, read> bricks: array<vec4<u32>>;

const BRICK_NODES: u32 = 9u;

fn coarse_heap(column: vec2<f32>, height: f32, fill: CoarseFill, key: u32) -> f32 {
    let source = fill.sources[key];
    let site = vec2<u32>(floor(column / bitcast<f32>(source.z)));
    let range = geometry[source.x + site.x + site.y * source.y];
    let voxel = fill.metres.xy;
    var value = 0.0;
    for (var lane = 0u; lane < range.y; lane++) {
        let index = geometry[range.x + lane / 4u][lane % 4u];
        let plume = plume_column(column, index);
        if plume.strength == 0.0 || height <= plume.bounds.x - voxel.y
            || height >= plume.bounds.x + plume.bounds.y {
            continue;
        }
        value = max(value, plume_filtered(plume, max(height, plume.bounds.x), voxel));
    }
    return value;
}

// Each workgroup fills part of one brick's nodes at the keys its job names,
// keeping the other keys of each node word.
@compute @workgroup_size(64)
fn fill_bricks(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let node = group.x * 64u + lane;
    let job_index = group.y + group.z * 65535u;
    if node >= BRICK_NODES * BRICK_NODES * BRICK_NODES || job_index >= bricks[0].x { return; }
    let job = bricks[job_index + 1u];
    let level = job.y & 15u;
    let mask = (job.y >> 4u) & 7u;
    let layer = job.y >> 8u;
    let fill = coarse_fills[level];
    let at = vec3(node % BRICK_NODES, node / (BRICK_NODES * BRICK_NODES), (node / BRICK_NODES) % BRICK_NODES);
    let world = vec2(bitcast<i32>(job.z), bitcast<i32>(job.w)) * 8 + vec2<i32>(at.xz);
    let column = vec2<f32>(world - fill.origin.xy) * fill.metres.x;
    let height = fill.metres.z + f32(layer * 8u + at.y) * fill.metres.y;
    let slot = job.x;
    let columns = fill.pool.y;
    let texel = vec3(
        (slot % columns) * BRICK_NODES + at.x,
        ((slot / columns) % columns) * BRICK_NODES + at.z,
        fill.pool.x + (slot / (columns * columns)) * BRICK_NODES + at.y,
    );
    let index = texel.x + fill.pool.z * (texel.y + fill.pool.w * texel.z);
    var word = profiles[index];
    for (var key = 0u; key < 3u; key++) {
        if (mask & (1u << key)) == 0u { continue; }
        let byte = u32(round(clamp(coarse_heap(column, height, fill, key), 0.0, 1.0) * 255.0));
        word = (word & ~(255u << (8u * key))) | (byte << (8u * key));
    }
    profiles[index] = word;
    textureStore(profiles_tex, vec3<i32>(texel), unpack4x8unorm(word));
}

// Each filled brick's occupancy: a bit for each of its 4 x 4 x 4 blocks of two
// voxels a side, set where any node of the block holds a key above zero. A
// trilinear read inside a clear block is zero at every key, so the view march
// skips it (WP47). The masks follow the page tables in the view buffer, whose
// word the job header's second word gives.
@group(0) @binding(6) var<storage, read_write> occupancy: array<u32>;
var<workgroup> occupied: array<atomic<u32>, 2>;

@compute @workgroup_size(64)
fn occupy_bricks(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let job_index = group.y + group.z * 65535u;
    let live = job_index < bricks[0].x;
    if lane < 2u { atomicStore(&occupied[lane], 0u); }
    workgroupBarrier();
    var slot = 0u;
    if live {
        let job = bricks[job_index + 1u];
        let fill = coarse_fills[job.y & 15u];
        slot = job.x;
        let columns = fill.pool.y;
        let origin = vec3(
            (slot % columns) * BRICK_NODES,
            ((slot / columns) % columns) * BRICK_NODES,
            fill.pool.x + (slot / (columns * columns)) * BRICK_NODES,
        );
        // The block's x, z and y, and its first node.
        let block = vec3(lane % 4u, (lane / 4u) % 4u, lane / 16u);
        var held = 0u;
        for (var i = 0u; i < 27u; i++) {
            let at = 2u * block + vec3(i % 3u, (i / 3u) % 3u, i / 9u);
            let texel = origin + at;
            held |= profiles[texel.x + fill.pool.z * (texel.y + fill.pool.w * texel.z)] & 0xffffffu;
        }
        if held != 0u {
            atomicOr(&occupied[lane / 32u], 1u << (lane % 32u));
        }
    }
    workgroupBarrier();
    if live && lane < 2u {
        occupancy[bricks[0].y + 2u * slot + lane] = atomicLoad(&occupied[lane]);
    }
}
