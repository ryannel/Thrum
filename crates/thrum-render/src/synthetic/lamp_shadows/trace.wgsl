@group(0) @binding(0) var scene_structure: acceleration_structure;
@group(0) @binding(1) var<uniform> refresh: LampMapRefresh;
@group(0) @binding(2) var distances: texture_storage_2d_array<r32float,write>;
// What no ray meets: people, cloth and trees in the wind.
@group(0) @binding(3) var faces: texture_depth_2d;
@group(0) @binding(4) var<uniform> carriers: LampCarriers;

// Pieces of whoever carries a lamp that one ray goes through before it stops at the next.
const PIECES: u32 = 8u;

fn shines_through(map: u32, thing: u32) -> bool {
    for (var row = 0u; row < 16u; row++) {
        let things = carriers.things[map][row];
        if any(things == vec4(thing)) { return true; }
        if things.w == ~0u { break; }
    }
    return false;
}

// Metal takes no ray query that is made inside a loop.
fn nearest(ray: RayDesc) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query,scene_structure,ray);
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query);
}

// One ray for each texel, from the lamp's own body out to its reach, and what was drawn there beside it.
@compute @workgroup_size(8,8,1)
fn trace(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.z >= refresh.count.x { return; }
    let row = refresh.maps[id.z];
    let direction = lamp_map_direction((vec2<f32>(id.xy)+0.5-LAMP_MAP_GUTTER)/LAMP_MAP_SIDE);
    var start = lamp_body_exit(mat3x3<f32>(row[1].xyz,row[2].xyz,row[3].xyz),direction);
    var away = LAMP_CLEAR;
    for (var piece = 0u; piece < PIECES; piece++) {
        let hit = nearest(RayDesc(RAY_FLAG_FORCE_OPAQUE,1u,start,max(row[0].w,start),row[0].xyz,direction));
        if hit.kind == RAY_QUERY_INTERSECTION_NONE { break; }
        if !shines_through(u32(row[1].w),hit.instance_custom_data) {
            away = hit.t;
            break;
        }
        start = hit.t+0.001;
    }
    if row[2].w > 0.0 { away = min(away,faces_distance(id.z,direction)); }
    textureStore(distances,id.xy,u32(row[1].w),vec4(away,0.0,0.0,0.0));
}
