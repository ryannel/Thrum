// Film, slick and agitation use swept area. Air is a volume per area.
// Spend the same fraction of local work on entrainment as in the bore.
// Lifting one equivalent air column through its mean depth costs ρgHV.
const HULL_FILM_WORK = 320.;
const AIR_PER_WORK = 0.065 / (1000. * 9.81 * AIR_SCALE * AIR_COLUMN);
const HULL_AIR_SHARE = AIR_PER_WORK * HULL_FILM_WORK;

// A stream turns back into the pressure trough behind a wet transom.
// Fall through the measured head is bounded by the approach speed.
// A hull that cannot sustain a drop supplies no turning flow.
fn transom_speed(advance: f32, rise: f32) -> f32 {
    return min(max(advance, 0.), sqrt(2. * 9.81 * max(0., -rise)));
}

// xy is the return velocity in hull coordinates. z is a unit-area
// density on the aft half plane. w is the share of the stern budget.
// Differentiate the stream function in the hull frame, s increasing
// aft and y across the beam. The integral of the added axial flow
// across any section is zero, with the outflow at the flanks.
fn transom_turn(hull: FoamHull, at: vec2<f32>, water_speed: vec2<f32>,
                spacing: f32, centre: vec2<f32>, dt: f32) -> vec4<f32> {
    let aft = -at.x - hull.extent_rate.x;
    let axis = hull.location_axis.zw;
    let u = dot(hull.velocity.xy - water_speed, axis);
    let half_width = hull.section.x;
    if aft <= 0. || half_width <= 0. || u <= 0. { return vec4(0.); }
    let stern = centre - axis * hull.extent_rate.x;
    let speed = transom_speed(u, wake_at(stern, dt).x);
    if speed <= 0. { return vec4(0.); }
    // A parcel travels U V/g while descending into the trough.
    // Convolve both widths with the transport footprint.
    let length_scale = u * speed / 9.81;
    let beam = min(half_width, length_scale);
    let filter2 = spacing * spacing / 6.;
    let inv = inverseSqrt(vec2(length_scale * length_scale, beam * beam) + filter2);
    let s = aft * inv.x;
    let y = at.y * inv.y;
    let bell = exp(-0.5 * (s * s + y * y)) * inv.x * inv.y;
    let jump = u + speed * s;
    let along = jump * (1. - y * y);
    let across = at.y * (speed - s * jump) * inv.x;
    let scale = length_scale * beam * bell;
    let fraction = speed / u;
    return vec4(scale * vec2(along, across), bell / 3.14159265, fraction * fraction);
}

// A submerged jet and its image above the surface. The pressure
// solver still owns water height. Here the jet only carries foam and
// supplies the local rate of entrainment from lost slip energy.
// Result is surface drift in m/s and the aeration rate in 1/s.
fn propeller_wash(hull: FoamHull, at: vec2<f32>, current: vec2<f32>, spacing: f32) -> vec3<f32> {
    let thrust = hull.velocity.zw;
    let force = length(thrust);
    if force == 0.0 { return vec3(0.0); }
    let shaft = thrust / force;
    let hub = -hull.extent_rate.x * hull.location_axis.zw;
    let aft = at - hub;
    let s = -dot(aft, shaft);
    let distance = length(aft);
    if s <= 0.0 || distance >= 5.0 { return vec3(0.0); }
    let side = dot(aft, vec2(-shaft.y, shaft.x));
    let depth = hull.extent_rate.w;
    let radius = max(0.01, 0.25 * hull.extent_rate.y);
    let intake = max(0.0, dot(contact_velocity(hull, hub) - current, shaft));
    let spread = 0.14;
    let width = radius + spread * s;
    let b2 = width * width;
    let overlap = exp(-2.0 * depth * depth / b2);
    if overlap == 0.0 { return vec3(0.0); }
    // Integrate axial momentum across the wet half-plane. The overlap
    // of the two Gaussians contributes the cross term in u squared.
    // T/(rho pi b^2) = U q + (1 + overlap) q^2 / 2. Use the positive root.
    let flux = force / (1000.0 * 3.14159265 * b2);
    let q = 2.0 * flux / (intake + sqrt(intake * intake + 2.0 * (1.0 + overlap) * flux));
    // Match the horizontal variance of the cell footprint. Integrating
    // over the normal to the jet preserves its transverse line integral.
    let filtered = b2 + spacing * spacing / 6.0;
    let profile = exp(-side * side / filtered) * inverseSqrt(filtered);
    let near = 1.0 - smoothstep(3.5, 5.0, distance);
    let surface = near * sqrt(overlap) * profile;
    let drift = -shaft * (2.0 * q * width * surface);
    // Positive decay -dq/ds from differentiating the same momentum
    // equation. Distribute -d(T q / 2)/ds over the emerging wake.
    let cross = q * q * overlap * (2.0 * depth * depth / b2);
    let decay = (spread / width) * (2.0 * flux + cross) / (intake + (1.0 + overlap) * q);
    let loss = 0.5 * force * decay * surface / sqrt(3.14159265);
    return vec3(drift, loss / HULL_FILM_WORK);
}
