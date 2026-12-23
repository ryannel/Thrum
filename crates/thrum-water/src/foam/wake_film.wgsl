// A transported area already counts the gaps between patches. Break
// it into smaller pieces by rank. Further opacity masks would consume
// the same air again. The two clocks below carry rank and relief together.
fn wake_patch(p: vec2<f32>, area: f32, footprint: f32, grain: ptr<function, vec4<f32>>) -> f32 {
    // Hermite-filtered lattice noise has sigma = (26/35)/sqrt(12).
    // The pixel box removes variance in proportion to the gradient
    // energy (as in swash_cover). Leave 2% for sub-grain bubbles.
    let sizes = vec4(1.33, 3.77, 8.7, 24.1) * footprint;
    let weights = sqrt(0.245) * inverseSqrt(vec4(1.) + (7. / 13.) * sizes * sizes);
    let variance = dot(weights, weights);
    if variance < 0.001 {
        *grain = vec4(0., 0., 0., 1.);
        return area;
    }
    let a = foam_grain(1.33 * p + vec2(0., 13.));
    let b = foam_grain(3.77 * p - vec2(0., 50.));
    let q = p + 0.08 * vec2(a.x, b.x);
    let c = foam_grain(8.7 * q);
    let d = foam_grain(24.1 * q + 0.7 * c.x);
    // Each coarse patch has a local fill. Spread it around the zero
    // contours of the two finer scales. This leaves narrow connected
    // rims at low fill and joins them into sheets at high fill.
    let noise = (sqrt(12.) * 35. / 26.) * (vec4(a.x,b.x,c.x,d.x) - 0.5) * weights;
    let coarse = noise.x + noise.y;
    let fine = noise.z + noise.w;
    let residual = 1. - dot(weights.xy, weights.xy);
    let fill = gaussian_lower_tail((film_quantile(area) - coarse) * inverseSqrt(residual));
    let rank = abs(2. * gaussian_lower_tail(fine * inverseSqrt(residual)) - 1.);
    let thickness = 1. - 2. * min(1., rank / max(0.0001, fill));
    let missing = 1. - variance;
    let face = fine * inverseSqrt(fine * fine + missing);
    let normal = weights.x * a.yz + weights.y * b.yz + face * (weights.z * c.yz + weights.w * d.yz);
    *grain = vec4(0.78 * normal, variance * thickness, 1.);
    if area >= 1. { return 1.; }
    // Both tails count here. Integrate the unresolved fine variation
    // over the central interval containing exactly the local fill.
    let half_width = film_quantile(0.5 + 0.5 * fill) * sqrt(residual);
    let gain = inverseSqrt(missing);
    return gaussian_lower_tail((half_width - fine) * gain)
         - gaussian_lower_tail((-half_width - fine) * gain);
}

fn wake_lace(point: vec2<f32>, stocks: vec4<f32>, current: vec2<f32>, ambient: vec2<f32>, footprint: f32,
             grain: ptr<function, vec4<f32>>) -> f32 {
    let area = clamp(stocks.y + stocks.z, 0., 1.);
    if area <= 0.0001 { return area; }
    var drift = current + 0.027 * foam_settings.time_wind.zw;
    for (var i = 0u; i < foam_settings.banks.z; i++) {
        let hull = foam_settings.hulls[i];
        if hull.extent_rate.w <= 0. && !hull_driven(hull) { continue; }
        let centre = hull.location_axis.xy - bitcast<f32>(foam_settings.window.w) * hull.velocity.xy;
        let at = point - centre;
        drift += propeller_wash(hull, at, current, footprint).xy;
        if hull.extent_rate.z > 0. && dot(at, at) <= pow(5. + hull.extent_rate.x, 2.) {
            let axis = hull.location_axis.zw;
            let side = vec2(-axis.y, axis.x);
            let local = vec2(dot(at, axis), dot(at, side));
            let turn = transom_turn(hull, local, ambient, footprint, centre, 0.);
            drift += axis * turn.x + side * turn.y;
        }
    }
    // A disturbed patch renews faster than a drifting cap. At each
    // wrap the outgoing sample and its time derivative have zero weight.
    let time = water.carriage.w / 0.8;
    let reading = carried_points(point, drift, vec2(fract(time), 0.8));
    let cycle = u32(floor(time));
    let other = cycle + u32(fract(time) >= 0.5);
    let p = reading.first + foam_renewal(cycle, 11.);
    let q = reading.second + foam_renewal(other, 32.);
    var a = vec4(0.);
    var b = vec4(0.);
    let first = wake_patch(p, area, footprint, &a);
    let second = wake_patch(q, area, footprint, &b);
    *grain = mix(b, a, reading.weight);
    return mix(second, first, reading.weight);
}
