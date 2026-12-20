// Cubic entry to the measured half beam. A rounded ellipse has a
// forward normal at the stem and throws an arch directly in front.
// The two sides of a pointed entry each have a finite entry angle.
struct Bow {
    point: vec2<f32>,
    normal: vec2<f32>,
}
fn bow_section(hull: FoamHull, lane: u32) -> Bow {
    let axis = hull.location_axis.zw;
    let side = select(-1.0, 1.0, (lane & 1u) != 0u) * vec2(-axis.y, axis.x);
    let extent = hull.extent_rate.xy;
    let x = 1.0 - f32(lane / 2u) / f32(BOW_STATIONS - 1u);
    let z = 1.0 - x * x * x;
    let origin = hull.location_axis.xy - bitcast<f32>(foam_settings.window.w) * hull.velocity.xy;
    let point = origin + axis * (x * extent.x) + side * (z * extent.y);
    return Bow(point, normalize(3.0 * x * x * extent.y * axis + extent.x * side));
}
