// A moving hull sweeps surface material to the side. The two sources
// below spend fractions of one drag budget in W. The propeller's slip
// power is a separate loss. Neither is another force on the surface.
fn hull_sweep(hull: FoamHull, at: vec2<f32>, current: vec2<f32>, ambient: vec2<f32>, spacing: f32,
              drift: ptr<function, vec2<f32>>) -> vec2<f32> {
    let axis = hull.location_axis.zw;
    let side = vec2(-axis.y, axis.x);
    let relative = hull.velocity.xy - current;
    let u = dot(relative, axis);
    let v = dot(relative, side);
    let extent = hull.extent_rate.xy;
    let half_beam = extent.y;
    let x = at.x / extent.x;
    let swept = hull.extent_rate.z / HULL_FILM_WORK; // m²/s at the wash conversion
    let filter2 = spacing * spacing / 6.;
    var velocity = vec2(0.);
    var rate = vec2(0.);
    if abs(x) <= 1. {
        let shape = hull_section(hull, x);
        let width = 0.16 * half_beam;
        let width2 = width * width + filter2 * (1. + shape.y * shape.y);
        let reach2 = 0.4 * half_beam * half_beam + filter2;
        // Per metre of length, n dot U includes the slant of the side.
        // Over both sides the positive part integrates to at most the
        // projected sweep below. A yaw rate adds at most the integral
        // of |yaw| (w |w'| + x) over the entry. This bound leaves the
        // same drag allocation for a turning or a straight hull.
        let yaw = hull.section.w;
        let turning = 0.5 * abs(yaw) * dot(extent, extent);
        let projected = 2. * half_beam * max(0., u) + extent.x * abs(v) + turning;
        let source = swept / (3. * max(0.01, projected)) * inverseSqrt(3.14159265 * width2);
        for (var sign_side = -1.; sign_side <= 1.; sign_side += 2.) {
            let n = vec2(shape.y, sign_side);
            let speed = vec2(u, v) + yaw * vec2(sign_side * shape.x, -at.x);
            let normal = dot(n, speed);
            let gap = at.y - sign_side * shape.x;
            if x > 0. {
                rate.x += source * max(0., normal) * exp(-gap * gap / width2);
            }
            // Remove the normal approach at contact. Keep tangential
            // motion so the material travels down the hull to the stern.
            velocity += n * (normal / dot(n,n)) * exp(-gap * gap / reach2);
        }
    } else if x < -1. {
        // The two streams leaving the transom contract toward the
        // centre. Their cross-stream velocity follows the same curve.
        let aft = -at.x - extent.x;
        let run = 1.45 * half_beam;
        var transom = 0.81 * half_beam;
        var contraction = 0.39 / half_beam;
        if hull.section.x >= 0. {
            // The outgoing streams start at the last wetted corners
            // and continue the tangent of the two runs aft.
            transom = hull.section.x;
            contraction = -hull_section(hull, -1.).y / max(0.01, transom);
        }
        let separation = transom * exp(-contraction * aft);
        let width = 0.35 * half_beam + 0.20 * aft;
        let width2 = width * width + filter2;
        // Correct at the same midstep as the birth footprint. Both
        // arms spend what remains after the central stream has turned.
        let centre = hull.location_axis.xy - 0.5 * foam_settings.time_wind.x * hull.velocity.xy;
        let turn = transom_turn(hull, at, ambient, spacing, centre, foam_settings.camera.z);
        velocity += turn.xy;
        rate.y += (swept / 8.) * turn.z * turn.w;
        let source = (1. - turn.w) * (swept / 16.) * exp(-aft / run) / run * inverseSqrt(3.14159265 * width2);
        for (var sign_side = -1.; sign_side <= 1.; sign_side += 2.) {
            let gap = at.y - sign_side * separation;
            let kernel = exp(-gap * gap / width2);
            rate.y += source * kernel;
            let approach = u + hull.section.w * sign_side * transom;
            velocity.y -= sign_side * contraction * separation * kernel * approach;
        }
    }
    *drift += axis * velocity.x + side * velocity.y;
    return rate;
}
