// A pixel of the kept frame in eight bytes: its reverse-Z depth in the first word, and in the second its
// colour with a shared exponent and how far its surface moved by itself. A ray reads mostly depths, so a
// small pixel is what makes it quick. The colour is in the picture's exposure, where 1 is about white, and
// is true to half a per cent of its brightest channel, which is finer than a display's steps.
const KEPT_LARGEST: vec3<f32> = vec3<f32>(255.0, 255.0, 127.0);
// The lowest of the 32 exponents. The highest holds all that half floats do.
const KEPT_LOWEST: f32 = -15.0;

fn pack_kept(colour: vec3<f32>, moved: f32) -> u32 {
    let bright = max(max(colour.r, colour.g), max(colour.b, 1e-5));
    var exponent = clamp(ceil(log2(bright)), KEPT_LOWEST, KEPT_LOWEST + 31.0);
    // A logarithm may come out short of the power of two that it stands on.
    exponent += select(0.0, 1.0, bright > exp2(exponent) && exponent < KEPT_LOWEST + 31.0);
    let parts = vec3<u32>(round(clamp(colour * exp2(-exponent), vec3<f32>(0.0), vec3<f32>(1.0)) * KEPT_LARGEST));
    return parts.r | (parts.g << 8u) | (parts.b << 16u) | (u32(exponent - KEPT_LOWEST) << 23u)
        | (u32(round(clamp(moved, 0.0, 1.0) * 15.0)) << 28u);
}

fn kept_depth(kept: vec2<u32>) -> f32 {
    return bitcast<f32>(kept.x);
}

fn kept_colour(kept: vec2<u32>) -> vec3<f32> {
    let parts = vec3<f32>(vec3<u32>(kept.y, kept.y >> 8u, kept.y >> 16u) & vec3<u32>(255u, 255u, 127u));
    return parts / KEPT_LARGEST * exp2(f32((kept.y >> 23u) & 31u) + KEPT_LOWEST);
}

// From 0 to 1.
fn kept_moved(kept: vec2<u32>) -> f32 {
    return f32(kept.y >> 28u) / 15.0;
}

// A tile's nearest and farthest depth.
fn kept_depths(kept: vec2<u32>) -> vec2<f32> {
    return bitcast<vec2<f32>>(kept);
}
