// After the large water surface and the opaque scene. Keep colour and
// reverse-Z from the same sample, including behind a stream hitting the sea.
@group(1) @binding(0) var local_depth: texture_depth_2d;
@group(1) @binding(2) var local_scene: texture_2d<f32>;
@group(1) @binding(3) var local_store: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8,8)
fn local_copy(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = id.xy;
    if all(pixel < vec2<u32>(view_aux.viewport_inv_viewport.xy)) {
        let c = textureLoad(local_scene,pixel,0).rgb;
        textureStore(local_store,pixel,vec4(c,textureLoad(local_depth,pixel,0)));
    }
}
