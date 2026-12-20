fn ambient_indirect(base: vec3<f32>, metalness: f32, roughness: f32,
                     n: vec3<f32>, v: vec3<f32>, ao: f32,
                     world_position: vec3<f32>, pixel_position: vec4<f32>, traced: f32) -> AmbientResponse {
    let unoccluded = indirect_radiance(base,metalness,roughness,n,v,ao,world_position,pixel_position);
    return AmbientResponse(unoccluded, max(vec3(0.0), unoccluded * (1.0 - traced)));
}
