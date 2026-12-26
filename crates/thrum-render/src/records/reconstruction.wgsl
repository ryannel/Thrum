struct ReconstructionParams {
    inverse: mat4x4<f32>,
    previous_view: mat4x4<f32>,
    view: mat4x4<f32>,
    state: vec4<f32>, // valid, stationary undersampled grid, drawn width, drawn height
    jitter: vec4<f32>,
    previous_extent: vec4<f32>, // the drawn size of the last picture
    // The part of the picture reached by lamps that have jumped since the last one: left, top, right, bottom.
    lamps_jumped: vec4<f32>,
}
