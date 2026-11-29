fn ambient_transmission(world_position: vec3<f32>, pixel: vec4<f32>) -> vec3<f32> {
    var distance = length(world_position - aerial_frame.camera_altitude.xyz);
    if AMBIENT_SHADOWED_AIR {
        distance = min(32000.0, distance);
    }
    return aerial_sample(distance, aerial_uv(pixel)).transmission;
}
