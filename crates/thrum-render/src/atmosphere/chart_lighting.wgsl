// GPU-owned overlay classification, haze and encoding tags. Only mode is
// supplied by the host, before any chart or reader is recorded.
struct ChartLighting {
    mode: u32,
    cloudy: u32,
    haze: f32,
    classifications: u32,
}

struct ReflectionTags {
    tags: array<vec4<u32>, 2>,
}

// The lower hemisphere of the overlay can be entirely transparent
// beneath a solid deck. On each side face the first upper texel is
// 1 / side above its centre in cube coordinates. Stop the bilinear
// footprint there at both the overlay and directional reflection reads.
// Keep the original direction for lower rays and all sky arithmetic.
fn sky_cube_direction(direction: vec3<f32>, side: u32) -> vec3<f32> {
    let edge = max(abs(direction.x), abs(direction.z)) / f32(side);
    let height = select(direction.y, max(direction.y, edge), direction.y >= 0.0);
    return vec3(direction.x, height, direction.z);
}
