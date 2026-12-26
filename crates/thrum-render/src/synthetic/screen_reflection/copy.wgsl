// LIGHTING WP4: copy the frame's finished scene colour, depth and storage scale
// into the view's one kept copy for the next frame's screen-space reflections,
// with how far each surface moved, and the nearest and farthest depth of each tile of 8 x 8 pixels and
// each block of 8 x 8 tiles. Expects `kept.wgsl`.
struct ScreenReflectionFrame {
    kept_view_proj: mat4x4<f32>,
    kept_inv_view_proj: mat4x4<f32>,
    current_to_previous: mat4x4<f32>,
    extent_phase_valid: vec4<u32>,
    drawn_tile_row: vec4<u32>,
    params: vec4<f32>,
    pixel: vec4<f32>,
}

@group(0) @binding(0) var source_colour: texture_2d<f32>;
@group(0) @binding(1) var source_depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> source_exposure: vec4<f32>;
@group(0) @binding(3) var kept_image: texture_storage_2d<rg32uint, write>;
@group(0) @binding(4) var<storage, read_write> kept_exposure: vec4<f32>;
@group(0) @binding(5) var source_motion: texture_2d<f32>;
@group(0) @binding(6) var<uniform> frame: ScreenReflectionFrame;

// Fractions of the image's height a surface may move by itself in one frame before
// its reflection starts to give way to the environment, and where it is gone.
const REFLECTION_MOVED_START: f32 = 0.01;
const REFLECTION_MOVED_END: f32 = 0.03;

// The nearest and farthest depth of 4 x 4 pixels, of a tile and of a row of tiles.
var<workgroup> parts: array<vec2<f32>, 256>;
var<workgroup> tiles: array<vec2<f32>, 64>;
var<workgroup> rows: array<vec2<f32>, 8>;

// How far the surface moved by itself, without the camera's part, from 0 to 1.
fn moved(coord: vec2<i32>, depth: f32) -> f32 {
    let motion = textureLoad(source_motion, coord, 0).xy;
    // The forward pass writes the largest half where a surface has no last place.
    if depth <= 0.0 || any(abs(motion) > vec2<f32>(60000.0)) {
        return 0.0;
    }
    let extent = vec2<f32>(frame.drawn_tile_row.xy);
    let pixel = vec2<f32>(coord) + 0.5;
    let uv = pixel / extent;
    let before = frame.current_to_previous * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    if before.w <= 0.0 {
        return 0.0;
    }
    let ndc = before.xy / before.w;
    let camera = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * extent - pixel;
    return smoothstep(REFLECTION_MOVED_START, REFLECTION_MOVED_END, length(motion - camera) / extent.y);
}

// The nearest and farthest depth in `a` and `b`. Where there is no surface the farthest is 2.
fn both(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(max(a.x, b.x), min(a.y, b.y));
}

fn keep_depths(at: vec2<u32>, depths: vec2<f32>) {
    textureStore(kept_image, vec2<i32>(at) + vec2<i32>(0, i32(frame.drawn_tile_row.z)),
        vec4<u32>(bitcast<vec2<u32>>(depths), 0u, 0u));
}

// One group copies a block of 64 x 64 pixels, 4 x 4 to each of its members. A few of them then join what
// they found, in steps of four or eight, so that nobody waits for a long walk of one.
@compute @workgroup_size(16, 16)
fn copy_frame(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(local_invocation_index) index: u32,
    @builtin(workgroup_id) block: vec3<u32>,
) {
    if id.x == 0u && id.y == 0u {
        kept_exposure = source_exposure;
    }
    var found = vec2<f32>(0.0, 2.0);
    for (var i = 0u; i < 16u; i++) {
        let place = id.xy * 4u + vec2<u32>(i & 3u, i >> 2u);
        if all(place < frame.drawn_tile_row.xy) {
            let coord = vec2<i32>(place);
            let depth = textureLoad(source_depth, coord, 0);
            let colour = textureLoad(source_colour, coord, 0).rgb;
            textureStore(kept_image, coord,
                vec4<u32>(bitcast<u32>(depth), pack_kept(colour, moved(coord, depth)), 0u, 0u));
            found = both(found, vec2<f32>(depth, select(2.0, depth, depth > 0.0)));
        }
    }
    parts[index] = found;
    workgroupBarrier();
    let tile = vec2<u32>(index & 7u, (index >> 3u) & 7u);
    if index < 64u {
        let first = 2u * tile.x + 32u * tile.y;
        found = both(both(parts[first], parts[first + 1u]), both(parts[first + 16u], parts[first + 17u]));
        let at = block.xy * 8u + tile;
        if all(at * 8u < frame.drawn_tile_row.xy) { keep_depths(at, found); }
        tiles[index] = found;
    }
    workgroupBarrier();
    if index < 8u {
        found = tiles[8u * index];
        for (var i = 1u; i < 8u; i++) { found = both(found, tiles[8u * index + i]); }
        rows[index] = found;
    }
    workgroupBarrier();
    if index == 0u {
        for (var i = 1u; i < 8u; i++) { found = both(found, rows[i]); }
        keep_depths(vec2<u32>(frame.drawn_tile_row.w, 0u) + block.xy, found);
    }
}
