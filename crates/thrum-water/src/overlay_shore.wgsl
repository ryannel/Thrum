fn overlay_shore(input: VertexOut) -> vec4<f32> {
    let body = surf.bodies[input.body];
    let wavelength = bitcast<f32>(water.overlay.z);
    if body.count == 0u || wavelength == 0.0 { return vec4(0.0); }
    let row = surface_pixel(input.rest, input.body);
    let stages = surf_stages(body, row.level);
    let cell = map_cell(input.rest);
    let sample = shore_sample(cell, input.rest, stages, water.overlay.y, wavelength, false);
    return vec4(sample.lag, sample.exposure, f32(sample.valid), f32(cell.inside));
}
