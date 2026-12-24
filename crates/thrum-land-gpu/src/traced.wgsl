// For a scene whose Sun is traced by rays.
fn ground_receives(plain: VertexOutput, surface: vec4<f32>) -> VertexOutput {
    var output = plain;
    output.shadow_surface = surface;
    return output;
}
