// What a texel of the picture gives the glow round it, for the passes that spread the light and for the
// display, which takes it back.

/// Luminance, in pre-exposed scene-linear units where white is about 1, that a texel's light
/// into the glow approaches however bright the texel is.
const GLOW_SOURCE_LIMIT: f32 = 800.0;

fn sanitize_rgb(c: vec3<f32>) -> vec3<f32> {
    let finite = (c == c) & (c <= vec3<f32>(65504.0));
    return max(select(vec3<f32>(0.0), c, finite), vec3<f32>(0.0));
}

/// Light a texel gives the glow: its own colour with luminance rolled off toward
/// `GLOW_SOURCE_LIMIT`. A Sun's disc is stored thousands of times brighter than white; spread
/// whole, its glow is itself brighter than white and draws as a solid disc, and a highlight a
/// few texels wide pulses as its samples cross the texel grid.
fn glow_source(c: vec3<f32>) -> vec3<f32> {
    let colour = sanitize_rgb(c);
    let luminance = dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722));
    return colour / (1.0 + luminance / GLOW_SOURCE_LIMIT);
}
