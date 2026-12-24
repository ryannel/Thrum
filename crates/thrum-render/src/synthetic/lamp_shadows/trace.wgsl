@group(0) @binding(0) var scene_structure: acceleration_structure;
@group(0) @binding(1) var<uniform> refresh: LampMapRefresh;
@group(0) @binding(2) var distances: texture_storage_2d_array<r32float,write>;

// Further than any lamp reaches: nothing is in the way.
const LAMP_CLEAR: f32 = 1e9;

// One ray for each texel, from the lamp's own body out to its reach.
@compute @workgroup_size(8,8,1)
fn trace(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.z >= refresh.count.x { return; }
    let row = refresh.maps[id.z];
    let direction = lamp_map_direction((vec2<f32>(id.xy)+0.5-LAMP_MAP_GUTTER)/LAMP_MAP_SIDE);
    let clear = lamp_body_exit(mat3x3<f32>(row[1].xyz,row[2].xyz,row[3].xyz),direction);
    var query: ray_query;
    rayQueryInitialize(&query,scene_structure,
        RayDesc(RAY_FLAG_FORCE_OPAQUE,1u,clear,max(row[0].w,clear),row[0].xyz,direction));
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    let away = select(LAMP_CLEAR,hit.t,hit.kind != RAY_QUERY_INTERSECTION_NONE);
    textureStore(distances,id.xy,u32(row[1].w),vec4(away,0.0,0.0,0.0));
}
