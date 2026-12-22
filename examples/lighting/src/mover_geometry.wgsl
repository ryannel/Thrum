// Both passes use the same local corners and the same published pose.
struct MoverPlacement {
    now: vec4<f32>,
    before: vec4<f32>,
    turn: vec4<f32>,
    previous_turn: vec4<f32>,
    lamp: vec4<f32>,
}
fn mover_corner(vertex: u32) -> vec3<f32> {
    let corners = array<u32, 36>(1u, 3u, 7u, 1u, 7u, 5u, 0u, 4u, 6u, 0u, 6u, 2u,
                                 2u, 6u, 7u, 2u, 7u, 3u, 0u, 1u, 5u, 0u, 5u, 4u,
                                 4u, 5u, 7u, 4u, 7u, 6u, 0u, 2u, 3u, 0u, 3u, 1u);
    let c = corners[vertex];
    return vec3(f32(c & 1u), f32((c >> 1u) & 1u), f32((c >> 2u) & 1u)) - vec3(0.5);
}
fn mover_turn(q: vec4<f32>, p: vec3<f32>) -> vec3<f32> {
    return p + 2.0 * cross(q.xyz, cross(q.xyz, p) + q.w * p);
}
fn mover_point(corner: vec3<f32>, at: vec4<f32>, q: vec4<f32>) -> vec3<f32> {
    if at.w == 0.0 {
        return at.xyz + (corner + vec3(0.0, 0.5, 0.0)) * vec3(0.6, 1.4, 0.6);
    }
    return at.xyz + mover_turn(q, corner * at.w);
}
