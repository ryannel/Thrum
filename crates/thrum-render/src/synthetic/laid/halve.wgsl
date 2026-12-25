// The next smaller picture of a pair.
@group(0) @binding(0) var above_tones: texture_2d_array<f32>;
@group(0) @binding(1) var above_leans: texture_2d_array<f32>;
@group(0) @binding(2) var under_tones: texture_storage_2d_array<rgba8unorm, write>;
@group(0) @binding(3) var under_leans: texture_storage_2d_array<rgba8unorm, write>;

@compute @workgroup_size(8, 8) fn halve(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(under_tones)) { return; }
    var tone = vec4(0.0);
    var lean = vec4(0.0);
    for (var index = 0u; index < 4u; index++) {
        let at = min(id.xy * 2u + vec2(index & 1u, index >> 1u), textureDimensions(above_tones) - 1u);
        tone += textureLoad(above_tones, at, 0, 0);
        lean += textureLoad(above_leans, at, 0, 0);
    }
    textureStore(under_tones, id.xy, 0, tone * 0.25);
    textureStore(under_leans, id.xy, 0, lean * 0.25);
}
