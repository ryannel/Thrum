@group(0) @binding(0) var faces: texture_depth_2d;
@group(0) @binding(1) var<uniform> refresh: LampMapRefresh;
@group(0) @binding(2) var<storage, read_write> maps: DrawnLampMaps;

@compute @workgroup_size(8,8,1)
fn fold(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.z >= refresh.count.x { return; }
    let direction = lamp_map_direction((vec2<f32>(id.xy)+0.5-LAMP_MAP_GUTTER)/LAMP_MAP_SIDE);
    let map = u32(refresh.maps[id.z][1].w);
    maps.distances[map][id.y*LAMP_MAP_TEXELS+id.x] = faces_distance(id.z,direction);
}
