// uv is the point's normalized position in the active view, top-left origin.
fn environment_aerial(world_point: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    return environment_aerial_volume(world_point,uv);
}

