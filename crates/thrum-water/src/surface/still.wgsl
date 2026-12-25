fn field_at(_point: vec2<f32>, _spacing: f32, _row: SurfaceRow) -> Field {
    return Field(vec4(0.0), vec4(0.0), vec4(0.0));
}

fn long_at(_point: vec2<f32>, _spacing: f32) -> Field {
    return Field(vec4(0.0), vec4(0.0), vec4(0.0));
}

fn transported_height(_motion: CascadeMotion, _band: u32, _slack: f32) -> f32 { return 0.0; }
fn transported_field(_motion: CascadeMotion, _band: u32) -> Field {
    return Field(vec4(0.0), vec4(0.0), vec4(0.0));
}

fn field_at_with_long(point: vec2<f32>, spacing: f32, row: SurfaceRow, _include_long: bool) -> Field {
    return field_at(point, spacing, row);
}
