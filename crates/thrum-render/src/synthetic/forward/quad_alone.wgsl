// In the place of `forward/quad.wgsl` for whatever has no neighbours to share its work with: a vertex, or
// a draw that lights only some of the pixels of a quad. Each finds everything itself.
const quad_shares: bool = false;
const QUAD_STEPS: f32 = 1024.0;
var<private> quad_place: vec2<f32> = vec2<f32>(0.0);

fn quad_enter(pixel: vec4<f32>) {}

fn quad_number() -> u32 {
    return 0u;
}

// As if all four pixels had found the same.
fn quad_sum(value: vec4<f32>) -> vec4<f32> {
    return 4.0 * value;
}

fn quad_first(whole: vec3<f32>) -> vec3<f32> {
    return whole;
}

fn quad_any(says: bool) -> bool {
    return says;
}

fn quad_is_close(from_eye: vec3<f32>, middle: vec3<f32>) -> bool {
    return false;
}

struct QuadSurface {
    position: vec3<f32>,
    normal: vec3<f32>,
}

fn quad_surface(position: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, pixel: vec4<f32>) -> QuadSurface {
    return QuadSurface(position, normal);
}
