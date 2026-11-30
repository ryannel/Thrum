@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(0) var overlay_depth: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn save_depth(@builtin(global_invocation_id) index: vec3<u32>) {
    let pixel = index.xy;
    if any(pixel >= min(textureDimensions(scene_depth), textureDimensions(overlay_depth))) {
        return;
    }
    textureStore(overlay_depth, vec2<i32>(pixel), vec4(textureLoad(scene_depth, vec2<i32>(pixel), 0)));
}
