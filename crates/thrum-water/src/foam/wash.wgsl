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
    return vec3(drift, loss / 320.0);
}
