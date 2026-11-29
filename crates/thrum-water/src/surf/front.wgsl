const BREAKING_FOAM_CENTRE: f32 = 0.21;
const BREAKING_FOAM_HALF_WIDTH: f32 = 0.19;

fn breaking_front_cover(phase: f32, strength: f32, continuity: f32) -> f32 {
    // The bright foam follows the upper face. At the ends, let the sheet
    // fade in its own cross-section as the crest loses continuation.
    let face = 1.0 - smoothstep(0.0, BREAKING_FOAM_HALF_WIDTH, abs(phase));
    return strength * continuity * continuity * face;
}
