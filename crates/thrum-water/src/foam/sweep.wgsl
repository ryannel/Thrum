// A moving hull sweeps surface material to the side. The two sources
// below spend fractions of one drag budget in W. The propeller's slip
// power is a separate loss. Neither is another force on the surface.
fn hull_sweep(hull: FoamHull, at: vec2<f32>, current: vec2<f32>, spacing: f32,
              drift: ptr<function, vec2<f32>>) -> vec2<f32> {
    let axis = hull.location_axis.zw;
    let side = vec2(-axis.y, axis.x);
    let relative = hull.velocity.xy - current;
    let u = dot(relative, axis);
    let v = dot(relative, side);
    let extent = hull.extent_rate.xy;
    let half_beam = extent.y;
    let x = at.x / extent.x;
    let swept = hull.extent_rate.z / 320.; // m²/s at the wash conversion
    let filter2 = spacing * spacing / 6.;
    var velocity = vec2(0.);
    var rate = vec2(0.);
    if abs(x) <= 1. {
        let shape = hull_section(extent, x);
        let width = 0.16 * half_beam;
        let width2 = width * width + filter2 * (1. + shape.y * shape.y);
        let reach2 = 0.4 * half_beam * half_beam + filter2;
        // Per metre of length, n dot U includes the slant of the side.
        // Over both sides the positive part integrates to at most the
        // projected sweep below. Equality holds in a straight run.
        let projected = 2. * half_beam * max(0., u) + extent.x * abs(v);
        let source = swept / (3. * max(0.01, projected)) * inverseSqrt(3.14159265 * width2);
        for (var sign_side = -1.; sign_side <= 1.; sign_side += 2.) {
            let n = vec2(shape.y, sign_side);
            let normal = dot(n, vec2(u, v));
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
        let separation = 0.81 * half_beam * exp(-0.39 * aft / half_beam);
        let width = 0.35 * half_beam + 0.20 * aft;
        let width2 = width * width + filter2;
        let source = (swept / 16.) * exp(-aft / run) / run * inverseSqrt(3.14159265 * width2);
        for (var sign_side = -1.; sign_side <= 1.; sign_side += 2.) {
            let gap = at.y - sign_side * separation;
            let kernel = exp(-gap * gap / width2);
            rate.y += source * kernel;
            velocity.y -= sign_side * 0.39 * separation / half_beam * kernel * u;
        }
    }
    *drift += axis * velocity.x + side * velocity.y;
    return rate;
}
