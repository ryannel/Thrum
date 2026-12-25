@group(0) @binding(0) var scene_structure: acceleration_structure;
@group(0) @binding(1) var<uniform> refresh: LampMapRefresh;
@group(0) @binding(2) var distances: texture_storage_2d_array<r32float,write>;
// What no ray meets: people, cloth and trees in the wind.
@group(0) @binding(3) var faces: texture_depth_2d;

// Pieces of whoever carries a lamp that one ray goes through before it stops at the next.
const PIECES: u32 = 8u;

// Whether what stands at `foot` is whoever carries the lamp, or is worn by them or holds it. `Carrier::holds` in
// cluster.rs.
fn lamp_carried_by(lamp: vec3<f32>, carrier: vec4<f32>, height: f32, foot: vec3<f32>) -> bool {
    let away = foot-carrier.xyz;
    return height > 0.0 && (distance(lamp,foot) <= 0.3
        || (length(away.xz) <= carrier.w && away.y >= -0.05 && away.y <= height));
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
        if !lamp_carried_by(row[0].xyz,row[4],row[3].w,hit.object_to_world[3]) {
            away = hit.t;
            break;
        }
        start = hit.t+0.001;
    }
    if row[2].w > 0.0 { away = min(away,faces_distance(id.z,direction)); }
    textureStore(distances,id.xy,u32(row[1].w),vec4(away,0.0,0.0,0.0));
}
