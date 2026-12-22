// Walk the two stored height intervals of each crossed canopy cell.
// Only residual streaks use these projected bounds. Coupled drops have
// already intersected the original faces at each historical crossing.
fn rain_slanted(rain: RainSurface, p: vec3<f32>, fall: f32) -> f32 {
    if p.y >= rain.region.w || any(rain.grid.xy == vec2(0.0)) { return 1.0; }
    if all(rain.streak.zw == vec2(0.0)) { return rain_calm(rain, p.xz, p.y); }
    let origin = (p.xz - rain.canopy.xy) / rain.canopy.z;
    let travel = -rain.streak.zw / (fall * rain.canopy.z);
    let extent = rain.grid.xy;
    let step = select(vec2(-1), vec2(1), travel >= vec2(0.0));
    let inv = vec2<f32>(step) / max(abs(travel), vec2(1e-10));
    let a = -origin * inv;
    let b = (extent - origin) * inv;
    let lo = min(a, b);
    let hi = max(a, b);
    var enter = max(0.0, max(lo.x, lo.y));
    let end = min(rain.region.w - p.y, min(hi.x, hi.y));
    if enter >= end { return 1.0; }
    var cell = clamp(vec2<i32>(floor(origin + enter * travel)), vec2(0), vec2<i32>(rain.grid.xy) - 1);
    var next = (vec2<f32>(cell + max(step, vec2(0))) - origin) * inv;
    var passed = vec2(0.0);
    var share = 1.0;
    for (var i = 0u; i <= u32(rain.grid.x + rain.grid.y); i += 1u) {
        let leave = min(end, min(next.x, next.y));
        let base = u32(rain.tiles.w) + 2u * (u32(cell.y) * u32(rain.grid.x) + u32(cell.x));
        for (var j = 0u; j < 2u; j += 1u) {
            let slice = canopy_load(rain_columns, base + j);
            if slice.w == 0.0 { break; }
            if slice.x <= p.y + leave && slice.y >= p.y + enter && all(passed != vec2(slice.w)) {
                if slice.z <= 0.0 { return 0.0; }
                share *= slice.z;
                passed = vec2(slice.w, passed.x);
            }
        }
        if leave >= end { break; }
        enter = leave;
        let cross_cell = next <= vec2(leave);
        cell += select(vec2(0), step, cross_cell);
        if any(cell < vec2(0)) || any(cell >= vec2<i32>(rain.grid.xy)) { break; }
        next += select(vec2(0.0), abs(inv), cross_cell);
    }
    return share;
}
