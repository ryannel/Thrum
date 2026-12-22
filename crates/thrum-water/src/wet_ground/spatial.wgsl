// The physical store already includes incidence, interception and relief.
// An opaque side must match both its plane and the actual triangle.
fn wet_side(point: vec3<f32>, normal: vec3<f32>, header: vec4<f32>) -> vec2<f32> {
    let grid = wet_load(1u);
    let bounds = wet_load(6u);
    let cell = floor((point.xz - grid.xy) / grid.z);
    if any(cell < vec2(0.0)) || any(cell >= vec2(grid.w, bounds.x)) { return vec2(0.0); }
    let list = wet_load(u32(bounds.y + grid.w * cell.y + cell.x));
    for (var j = 0u; j < u32(list.y); j += 1u) {
        let face = u32(wet_load(u32(list.x) + j / 4u)[j % 4u]) - 1u;
        let base = u32(bounds.z) + 3u * face;
        let a = wet_load(base);
        let b = wet_load(base + 1u);
        let c = wet_load(base + 2u);
        let n = vec3(a.w, b.w, c.w);
        let d = point - a.xyz;
        let facing = dot(n, normal);
        if abs(facing) < 0.7 || abs(dot(n, d)) > 0.008 { continue; }
        let uv = vec2(dot(b.xyz, d), dot(c.xyz, d));
        if any(uv < vec2(-0.0002)) || uv.x + uv.y > 1.0002 { continue; }
        let film = wet_load(u32(header.w) + face);
        return select(film.zw, film.xy, facing >= 0.0);
    }
    return vec2(0.0);
}
