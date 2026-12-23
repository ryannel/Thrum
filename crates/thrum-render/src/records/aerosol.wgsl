struct AerosolUniform {
    extinction: array<vec4<f32>, 2>,
    scattering: array<vec4<f32>, 2>,
    surface_extinction: vec4<f32>,
    asymmetry: vec4<f32>,
}
