// The interval traversal is shared by residual streaks and by the
// unresolved water response below a moving body. The near schedule
// intersects the original faces and keeps its historical crossings.
fn rain_intervals(p: vec3f, slope: vec2f, lattice: vec4f, extent: vec2f, base_index: u32) -> f32 {
    if p.y >= lattice.w { return 1.0; }
    let origin = (p.xz - lattice.xy) / lattice.z;
    let travel = -slope / lattice.z;
    let step = select(vec2(-1), vec2(1), travel >= vec2(0.0));
    let inv = vec2<f32>(step) / max(abs(travel), vec2(1e-10));
    let a = -origin * inv;
    let b = (extent - origin) * inv;
    let lo = min(a, b);
    let hi = max(a, b);
    var enter = max(0.0, max(lo.x, lo.y));
    let end = min(lattice.w - p.y, min(hi.x, hi.y));
    if enter >= end { return 1.0; }
    var cell = clamp(vec2<i32>(floor(origin + enter * travel)), vec2(0), vec2<i32>(extent) - 1);
    var next = (vec2<f32>(cell + max(step, vec2(0))) - origin) * inv;
    var passed = vec2(0.0);
    var share = 1.0;
    for (var i = 0u; i <= u32(extent.x + extent.y); i += 1u) {
        let leave = min(end, min(next.x, next.y));
        let base = base_index + 2u * (u32(cell.y) * u32(extent.x) + u32(cell.x));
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
        if any(cell < vec2(0)) || any(cell >= vec2<i32>(extent)) { break; }
        next += select(vec2(0.0), abs(inv), cross_cell);
    }
    return share;
}

fn rain_to_local(q: vec4f, v: vec3f) -> vec3f {
    let a = 2.0 * cross(q.xyz,v);
    return v + q.w * a + cross(q.xyz,a);
}

fn rain_moving(rain: RainSurface, p: vec3f, fall: f32) -> f32 {
    var share = 1.0;
    for (var i = 0u; i < u32(rain.moving.y); i += 1u) {
        let start = u32(rain.moving.x) + 6u*i;
        let origin = canopy_load(rain_columns,start);
        if p.y > origin.w { continue; }
        let q = canopy_load(rain_columns,start + 1u);
        let offset = p - origin.xyz;
        let local = rain_to_local(q,offset);
        let lattice = canopy_load(rain_columns,start + 4u);
        if local.y >= lattice.w { continue; }
        let twist = canopy_load(rain_columns,start + 3u).xyz;
        let linear = canopy_load(rain_columns,start + 2u);
        let relative = linear.xyz + vec3f(0.0,linear.w - fall,0.0) - cross(twist,offset);
        let velocity = rain_to_local(q,relative);
        if velocity.y >= 0.0 { continue; }
        let extent = canopy_load(rain_columns,start + 5u);
        share *= rain_intervals(local, velocity.xz / -velocity.y, lattice, extent.xy, u32(extent.z));
        if share == 0.0 { break; }
    }
    return share;
}
