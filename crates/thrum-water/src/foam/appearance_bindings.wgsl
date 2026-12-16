const FOAM_ENABLED: bool = true;
@group(3) @binding(12) var foam_pattern: texture_2d<f32>;

fn pattern_side()->u32 {return textureDimensions(foam_pattern).x;}
fn pattern_value(uv:vec2<f32>,mip:f32)->f32 {
    return textureSampleLevel(foam_pattern, periodic, uv, mip).a;
}
