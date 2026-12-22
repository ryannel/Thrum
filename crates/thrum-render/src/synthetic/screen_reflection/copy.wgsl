// LIGHTING WP4: copy the frame's finished scene colour, depth and storage scale
// into the view's one kept copy (rgb = colour, a = reverse-Z depth) for the
// next frame's screen-space reflections.
@group(0) @binding(0) var source_colour: texture_2d<f32>;
@group(0) @binding(1) var source_depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> source_exposure: vec4<f32>;
@group(0) @binding(3) var kept_image: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var<storage, read_write> kept_exposure: vec4<f32>;

@compute @workgroup_size(8, 8)
fn copy_frame(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x == 0u && id.y == 0u {
        kept_exposure = source_exposure;
    }
    let extent = textureDimensions(kept_image);
    if id.x >= extent.x || id.y >= extent.y {
        return;
    }
    let coord = vec2<i32>(id.xy);
    let colour = textureLoad(source_colour, coord, 0);
    let depth = textureLoad(source_depth, coord, 0);
    textureStore(kept_image, coord, vec4<f32>(colour.rgb, depth));
}
