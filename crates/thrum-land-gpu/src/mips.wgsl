// Halve a pair of pictures. The first holds square roots of colours, and light adds up in colours.
@group(0) @binding(0) var above: texture_2d_array<f32>;
@group(0) @binding(1) var under: texture_storage_2d_array<rgba8unorm, write>;

@compute @workgroup_size(8, 8) fn halve(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(under)) { return; }
    for (var layer = 0u; layer < 2u; layer++) {
        var sum = vec4(0.0);
        for (var index = 0u; index < 4u; index++) {
            let at = min(id.xy * 2u + vec2(index & 1u, index >> 1u), textureDimensions(above) - 1u);
            let one = textureLoad(above, at, layer, 0);
            sum += select(one, vec4(one.rgb * one.rgb, one.a), layer == 0u);
        }
        sum *= 0.25;
        textureStore(under, id.xy, layer, select(sum, vec4(sqrt(sum.rgb), sum.a), layer == 0u));
    }
}
