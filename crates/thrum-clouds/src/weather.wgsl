struct Params {
    integers: vec4<u32>,
    rows: vec4<u32>,
    generation: vec4<u32>,
};
struct SampledColumn {
    field: vec4<f32>,
    optical: vec4<f32>,
    procedural: vec4<f32>,
    material: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var columns: texture_storage_2d_array<rgba32float,write>;
@group(0) @binding(2) var optical: texture_storage_2d_array<rgba32float,write>;
@group(0) @binding(3) var identities: texture_storage_2d_array<rgba32uint,write>;
@group(0) @binding(4) var<storage,read> axes: array<u32>;
@group(0) @binding(5) var<storage,read> sampled: array<SampledColumn>;

fn hash(i: u32, j: u32, g: u32, stream: u32) -> u32 {
    var x = i * 0x9e3779b1u + j * 0x85ebca77u + g * 0xc2b2ae3du +
        (stream + 131u * p.integers.w) * 0x27d4eb2fu;
    x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
    x = (x ^ (x >> 12u)) * 0x297a2d39u;
    return x ^ (x >> 15u);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.rows.z || id.y >= p.rows.y { return; }
    let row = (p.rows.x + id.y) % p.rows.z;
    let site = vec2(axes[id.x], axes[p.rows.z + row]);
    var generation_mask = 0u;
    for (var di = -1; di <= 1; di++) {
        for (var dj = -1; dj <= 1; dj++) {
            let i = site.x + u32(di);
            let j = site.y + u32(dj);
            if p.generation.x < hash(i, j, 0u, 1u) {
                generation_mask |= 1u << u32((di + 1) * 3 + dj + 1);
            }
        }
    }
    let value = sampled[id.x + id.y * p.rows.z];
    let q = vec2<i32>(i32(id.x), i32(row));
    let layer = i32(p.rows.w);
    let fades = value.optical.xy;
    let deck_depth = value.procedural.x;
    let deck_tau = deck_depth * value.procedural.y * value.material.x * (1.0 - 0.5 * (fades.x + fades.y));
    let top = max(value.field.x + deck_depth, value.procedural.z);
    textureStore(columns, q, layer, vec4(value.field.x, top, value.field.yz));
    textureStore(optical, q, layer, vec4(value.field.w, deck_tau + value.procedural.w, fades));
    textureStore(optical, q, layer + i32(p.generation.y), value.procedural);
    textureStore(optical, q, layer + 2 * i32(p.generation.y), value.material);
    let generation = p.integers.z - u32(p.generation.x < hash(site.x, site.y, 0u, 1u));
    textureStore(identities, q, layer, vec4(site, generation, generation_mask));
}
