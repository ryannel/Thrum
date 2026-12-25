// For a scene whose Sun is traced by rays.
fn ground_receives(plain: VertexOutput, surface: vec4<f32>) -> VertexOutput {
    var output = plain;
    output.shadow_surface = surface;
    return output;
}
// Whether the Sun reaches a point of a blade. The ground that rays find is a little coarser than what
// is drawn, so it may lie above the blade's own foot. Seen from below it hides nothing.
fn grass_sun(point: vec3<f32>, slope: vec3<f32>) -> f32 {
    var query: ray_query;
    let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT | RAY_FLAG_CULL_BACK_FACING;
    rayQueryInitialize(&query, scene_structure, RayDesc(flags, 1u, 0.0, 1e30, point + slope * 0.12,
        light.direction_to_light.xyz));
    while rayQueryProceed(&query) {}
    let blocked = rayQueryGetCommittedIntersection(&query).kind != RAY_QUERY_INTERSECTION_NONE;
    return select(1.0, 0.0, blocked);
}
