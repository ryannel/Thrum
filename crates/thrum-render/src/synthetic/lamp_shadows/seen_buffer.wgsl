@group(1) @binding(17) var<storage, read> lamp_map_distances: array<f32>;

// Four texels from `corner`, in the order a gather answers: (0,1), (1,1), (1,0), (0,0).
fn lamp_map_block(corner: vec2<f32>, layer: u32) -> vec4<f32> {
    let texel = vec2<u32>(corner);
    let first = (layer*LAMP_MAP_TEXELS+texel.y)*LAMP_MAP_TEXELS+texel.x;
    return vec4(lamp_map_distances[first+LAMP_MAP_TEXELS],lamp_map_distances[first+LAMP_MAP_TEXELS+1u],
        lamp_map_distances[first+1u],lamp_map_distances[first]);
}
