// WP19 complementary tier dissolve. Each tier of a plant keeps only the pixels whose steady
// noise value lies in its own half-open coverage interval [lo, hi); adjacent tiers' intervals
// partition [0, 1), so every covered pixel of a crossover is shaded by exactly one tier. The
// noise is interleaved-gradient: high frequency in space and fixed in time.
fn plant_dither(pixel: vec2<f32>) -> f32 {
    let p = floor(pixel);
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

fn plant_dissolved(pixel: vec2<f32>, cover: vec2<f32>) -> bool {
    let d = plant_dither(pixel);
    return d < cover.x || d >= cover.y;
}
