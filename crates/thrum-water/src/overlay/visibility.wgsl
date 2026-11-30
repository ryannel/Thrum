@group(1) @binding(5) var overlay_depth: texture_2d<f32>;

fn overlay_visibility(world: vec3<f32>) -> f32 {
    // Compare at the scene's drawn scale and jitter. The overlay itself is
    // rasterized in the unjittered output after reconstruction.
    let clip = view.view_proj * vec4(world, 1.0);
    let reverse_z = clip.z / clip.w;
    let uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
    let drawn = vec2<i32>(view_aux.viewport_inv_viewport.xy);
    let size = vec2<i32>(textureDimensions(overlay_depth));
    let projected = uv * vec2<f32>(drawn);
    let pixel = clamp(vec2<i32>(floor(projected)), vec2(0), min(drawn, size) - 1);
    let nearest = textureLoad(overlay_depth, pixel, 0).x;
    // Reverse-Z is affine over a triangle. Compare both depths at the
    // same texel centre even on a steep face in a small render extent.
    let offset = vec2<f32>(pixel) + 0.5 - projected;
    let drawn_per_output = vec2(dpdx(projected.x), dpdy(projected.y));
    let gradient = vec2(dpdx(reverse_z), dpdy(reverse_z)) / max(drawn_per_output, vec2(0.001));
    let at_texel = reverse_z + dot(gradient, offset);
    let bias = max(0.000001, 0.003 * abs(reverse_z));
    return f32(nearest <= at_texel + bias);
}
