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
    let normal = weights.x * a.yz + weights.y * b.yz + weights.z * c.yz + weights.w * d.yz;
    let z = (sqrt(12.) * 35. / 26.) * dot(vec4(a.x,b.x,c.x,d.x) - 0.5, weights);
    // Relative position within the occupied ranks, centred on zero.
    // Thicker parts are brighter. Lose that contrast with resolution.
    let rank = gaussian_lower_tail(z);
    let thickness = 1. - 2. * min(1., rank / area);
    *grain = vec4(0.78 * normal, variance * thickness, 1.);
    if area >= 1. { return 1.; }
    return gaussian_lower_tail((film_quantile(area) - z) * inverseSqrt(1. - variance));
}

fn wake_lace(point: vec2<f32>, stocks: vec4<f32>, current: vec2<f32>, footprint: f32,
             grain: ptr<function, vec4<f32>>) -> f32 {
    let area = clamp(stocks.y + stocks.z, 0., 1.);
    if area <= 0.0001 { return area; }
    var drift = current + 0.027 * foam_settings.time_wind.zw;
    for (var i = 0u; i < foam_settings.banks.z; i++) {
        let hull = foam_settings.hulls[i];
        if hull.extent_rate.w <= 0. { continue; }
        let at = point - hull.location_axis.xy + bitcast<f32>(foam_settings.window.w) * hull.velocity.xy;
        drift += propeller_wash(hull, at, current, footprint).xy;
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
