// Recover the rounding errors in a projected sum. A close camera on an
// island hundreds of metres from the origin otherwise loses depth precision
// when its translation nearly cancels the world position.
fn river_sum_error(a: vec4<f32>, b: vec4<f32>, sum: vec4<f32>) -> vec4<f32> {
    let b_part = sum - a;
    return (a - (sum - b_part)) + (b - b_part);
}

fn river_clip(world: vec3<f32>) -> vec4<f32> {
    let m = view.view_proj;
    let x = m[0] * world.x;
    let y = m[1] * world.y;
    let z = m[2] * world.z;
    let a = m[3] + x;
    let b = a + y;
    let c = b + z;
    let product_error = fma(m[0], vec4(world.x), -x)
        + fma(m[1], vec4(world.y), -y) + fma(m[2], vec4(world.z), -z);
    return c + (product_error + river_sum_error(m[3], x, a)
        + river_sum_error(a, y, b) + river_sum_error(b, z, c));
}

fn cross2(a: vec2<f32>, b: vec2<f32>) -> f32 {
    return a.x * b.y - a.y * b.x;
}

fn solve_horizontal(a: vec2<f32>, b: vec2<f32>, rhs: vec2<f32>, det: f32) -> vec2<f32> {
    return vec2(cross2(rhs, b), cross2(a, rhs)) / det;
}

struct RiverOutput {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
    @builtin(frag_depth) depth: f32,
}

// Positive on the visible side of the reverse-Z near plane.
fn river_near_plane() -> vec4<f32> {
    let m = view.view_proj;
    return vec4(m[0].w - m[0].z, m[1].w - m[1].z, m[2].w - m[2].z, m[3].w - m[3].z);
}
