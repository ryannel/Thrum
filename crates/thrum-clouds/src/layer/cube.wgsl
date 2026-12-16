fn overlay_direction(face: u32, uv: vec2<f32>) -> vec3<f32> {
    let q = 2.0 * uv - 1.0;
    switch face {
        case 0u: { return normalize(vec3(1.0, -q.y, -q.x)); }
        case 1u: { return normalize(vec3(-1.0, -q.y, q.x)); }
        case 2u: { return normalize(vec3(q.x, 1.0, q.y)); }
        case 3u: { return normalize(vec3(q.x, -1.0, -q.y)); }
        case 4u: { return normalize(vec3(q.x, -q.y, 1.0)); }
        default: { return normalize(vec3(-q.x, -q.y, -1.0)); }
    }
}
