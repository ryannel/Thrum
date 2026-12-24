@group(1) @binding(17) var<storage, read> lamp_map_distances: DrawnLampMaps;

fn lamp_map_of(index: u32) -> vec4<f32> { return lamp_map_distances.lamps[index]; }

// Four texels from `corner`, in the order a gather answers: (0,1), (1,1), (1,0), (0,0).
fn lamp_map_block(corner: vec2<f32>, layer: u32) -> vec4<f32> {
    let texel = vec2<u32>(corner);
    let first = texel.y*LAMP_MAP_TEXELS+texel.x;
    let below = first+LAMP_MAP_TEXELS;
    return vec4(lamp_map_distances.distances[layer][below],lamp_map_distances.distances[layer][below+1u],
        lamp_map_distances.distances[layer][first+1u],lamp_map_distances.distances[layer][first]);
}
