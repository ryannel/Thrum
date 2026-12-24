@group(1) @binding(16) var<uniform> lamp_maps: LampMaps;
@group(1) @binding(17) var lamp_map_distances: texture_2d_array<f32>;
@group(1) @binding(43) var lamp_map_sampler: sampler;

fn lamp_map_of(index: u32) -> vec4<f32> { return lamp_maps.lamps[index]; }

// Four texels from `corner`, in the order a gather answers: (0,1), (1,1), (1,0), (0,0).
fn lamp_map_block(corner: vec2<f32>, layer: u32) -> vec4<f32> {
    return textureGather(0,lamp_map_distances,lamp_map_sampler,(corner+1.0)/f32(LAMP_MAP_TEXELS),layer);
}
