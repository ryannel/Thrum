// Keep the full solve whenever the raster hit is under water, transformed,
// too close to the horizon, not registered, or can exchange a receiver.
fn play_ray(folded: bool, below: bool, eye: f32, level: f32, ray: vec2<f32>,
            layer: u32, joins: u32) -> bool {
    return !folded && !below && eye > level && dot(ray, ray) <= 64.0 && layer != 0u && joins == 0u;
}

fn play_crossing(step: u32, best: u32, error: f32, prior: f32) -> bool {
    return step > 0u && best + 1u >= step && (error < 0.0) != (prior < 0.0);
}

// Limit the width of the crossing in metres and in rendered pixels.
fn play_span(span: f32, delta: vec2<f32>) -> bool {
    return abs(span) <= 0.005 && dot(delta, delta) <= 0.5625;
}

fn play_cell(here: vec2<f32>, there: vec2<f32>) -> bool {
    return all(floor(here) == floor(there)) &&
        all(fract(here) > vec2(0.0)) && all(fract(there) > vec2(0.0));
}

fn play_sheet(inside: bool, candidates: u32, id: u32, heights: vec4<f32>,
              level: f32, swash: f32) -> bool {
    return inside && candidates == (1u << id) && all(heights < vec4(level - max(0.125, 2.0 * swash)));
}
