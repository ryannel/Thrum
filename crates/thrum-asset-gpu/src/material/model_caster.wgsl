// The alpha test of a masked model material in a Sun depth pass. The caster declares
// MODEL_GROUP, the index of the group that holds the material, ahead of this text.
struct CasterMaterial {
    base: vec4<f32>,
    emissive_cutoff: vec4<f32>,
    surface: vec4<f32>,
    flags: vec4<u32>,
    texture_layers: vec4<u32>,
    transmission: vec4<f32>,
}
@group(MODEL_GROUP) @binding(0) var<storage, read> materials: array<CasterMaterial>;
@group(MODEL_GROUP) @binding(1) var base_textures: texture_2d_array<f32>;
@group(MODEL_GROUP) @binding(5) var material_sampler: sampler;

struct MaskedCaster {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@fragment fn masked_caster(input: MaskedCaster) {
    let material = materials[0];
    let alpha = textureSample(base_textures, material_sampler, input.uv,
        i32(material.texture_layers.x)).a;
    if alpha * material.base.a < material.emissive_cutoff.w { discard; }
}
