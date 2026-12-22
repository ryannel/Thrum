// LIGHTING WP4: copy the frame's finished scene colour, depth and storage scale
// into the view's one kept copy for the next frame's screen-space reflections,
// with how far each surface moved and each 8 x 8 tile's nearest and farthest depth.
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
@group(0) @binding(3) var kept_image: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var<storage, read_write> kept_exposure: vec4<f32>;
@group(0) @binding(5) var source_motion: texture_2d<f32>;
@group(0) @binding(6) var<uniform> frame: ScreenReflectionFrame;

// Fractions of the image's height a surface may move by itself in one frame before
// its reflection starts to give way to the environment, and where it is gone.
const REFLECTION_MOVED_START: f32 = 0.01;
const REFLECTION_MOVED_END: f32 = 0.03;

var<workgroup> tile_depth: array<f32, 64>;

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

@compute @workgroup_size(8, 8)
fn copy_frame(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(local_invocation_index) index: u32,
    @builtin(workgroup_id) tile: vec3<u32>,
) {
    if id.x == 0u && id.y == 0u {
        kept_exposure = source_exposure;
    }
    let coord = vec2<i32>(id.xy);
    var depth = 0.0;
    if all(id.xy < frame.drawn_tile_row.xy) {
        depth = textureLoad(source_depth, coord, 0);
        var colour = textureLoad(source_colour, coord, 0).rgb;
        // Scene colour is half float, so blue's low thirteen bits are empty.
        let bits = u32(round(moved(coord, depth) * 255.0));
        colour.b = bitcast<f32>((bitcast<u32>(max(colour.b, 1e-7)) & 0xffffff00u) | bits);
        textureStore(kept_image, coord, vec4<f32>(colour, depth));
    }
    tile_depth[index] = depth;
    workgroupBarrier();
    if index != 0u {
        return;
    }
    var nearest = 0.0;
    var farthest = 2.0;
    for (var i = 0u; i < 64u; i = i + 1u) {
        let at = tile_depth[i];
        nearest = max(nearest, at);
        farthest = min(farthest, select(2.0, at, at > 0.0));
    }
    textureStore(kept_image, vec2<i32>(tile.xy) + vec2<i32>(0, i32(frame.drawn_tile_row.z)),
        vec4<f32>(nearest, farthest, 0.0, 0.0));
}
