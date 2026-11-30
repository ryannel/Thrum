@group(1) @binding(5) var overlay_depth: texture_2d<f32>;

fn overlay_visibility(world: vec3<f32>) -> f32 {
    // Compare at the scene's drawn scale and jitter. The overlay itself is
    // rasterized in the unjittered output after reconstruction.
    let clip = view.view_proj * vec4(world, 1.0);
    let reverse_z = clip.z / clip.w;
    let uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
    let drawn = vec2<i32>(view_aux.viewport_inv_viewport.xy);
    let size = vec2<i32>(textureDimensions(overlay_depth));
    let pixel = clamp(vec2<i32>(uv * vec2<f32>(drawn)), vec2(0), min(drawn, size) - 1);
    let nearest = textureLoad(overlay_depth, pixel, 0).x;
    let bias = max(0.000001, 0.003 * abs(reverse_z));
    return f32(nearest <= reverse_z + bias);
}
