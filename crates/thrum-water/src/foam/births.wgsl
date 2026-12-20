struct Parcel {
    stocks: vec4<f32>,
    movement: vec4<f32>, // displacement in cells, diffusivity weight, shore birth rate
}
@group(0) @binding(11) var<storage, read_write> parcels: array<Parcel>;

struct FilteredWave {
    height: f32,
    differential: vec3<f32>,
    horizontal: vec2<f32>,
}
fn add_births(stocks: vec4<f32>, rates: vec4<f32>, dt: f32) -> vec4<f32> {
    let room = max(0.0, 1.0 - stocks.y - stocks.z);
    return stocks + max(vec4(0.0), vec4(1.0 - stocks.x, room, 0.0, 1.0 - stocks.w)) * (1.0 - exp(-rates * dt));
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
    let aft = at + hull.extent_rate.x * hull.location_axis.zw;
    let s = -dot(aft, shaft);
    let distance = length(aft);
    if s <= 0.0 || distance >= 5.0 { return vec3(0.0); }
    let side = dot(aft, vec2(-shaft.y, shaft.x));
    let depth = hull.extent_rate.w;
    let radius = max(0.01, 0.25 * hull.extent_rate.y);
    let intake = max(0.0, dot(hull.velocity.xy - current, shaft));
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

fn hull_births(point: vec2<f32>, current: vec2<f32>, spacing: f32,
               drift: ptr<function, vec2<f32>>) -> vec4<f32> {
    var rates = vec4(0.0);
    for (var index = 0u; index < foam_settings.banks.z; index++) {
        let hull = foam_settings.hulls[index];
        let at = point - hull.location_axis.xy + 0.5 * foam_settings.time_wind.x * hull.velocity.xy;
        let ext = hull.extent_rate.xy;
        if dot(at, at) > pow(5.0 + ext.x, 2.0) { continue; }
        if hull.extent_rate.w > 0.0 {
            let wash = propeller_wash(hull, at, current, spacing);
            *drift += wash.xy;
            rates += vec4(0.95, 0.53, 0.0, 0.04) * wash.z;
        }
        // A fixed obstruction sheds on the downstream side of the current.
        // Moving hulls retain their contact and stern sources.
        let flow = length(current);
        if all(hull.velocity.xy == vec2(0.0)) && flow > 0.0 {
            let downstream = current / flow;
            let along = dot(at, downstream);
            let across = dot(at, vec2(-downstream.y, downstream.x));
            let behind = along - ext.x * 0.5;
            if behind > 0.0 {
                let core = exp(-0.85 * behind - pow(across / (ext.y + 0.14 * behind), 2.0));
                let contact = 1.0 + 0.85 * exp(-3.2 * behind);
                let birth = min(3.3, 1.45 * flow * flow) * core * contact;
                rates += vec4(0.60, 0.72, 0.0, 0.14) * birth;
            }
            continue;
        }
        let direction = hull.location_axis.zw;
        let local = vec2(dot(at, direction), dot(at, vec2(-direction.y, direction.x)));
        let speed = max(0.0, length(hull.velocity.xy - current) - 0.22);
        let edge = length(local / (ext + spacing * 0.25));
        let contact = exp(-16.0 * (edge - 0.85) * (edge - 0.85)) * speed * speed;
        let aft = max(0.0, -local.x - ext.x * 0.7);
        let stern = select(0.0, exp(-0.85 * aft - pow(local.y / (ext.y + 0.35 + aft * 0.13), 2.0)), aft >= 0.0);
        let work = select(0.0, max(0.0, hull.extent_rate.z - 25.0) * 0.00016 * stern, local.x <= -ext.x * 0.7);
        rates += vec4(0.6 * contact + work, 0.32 * contact + 0.8 * work, 0.0, 0.14 * work);
        // The stationary pressure dent and its settling transient carry no
        // horizontal drag power. Exclude that footprint from wake breaking.
        if speed == 0.0 && work == 0.0 {
            rates.z = max(rates.z, 1.0 - smoothstep(1.55, 2.45, edge));
        }
    }
    // A hit is already an integrated impulse. Deposit once over the
    // step with a footprint broad enough for this level of the field.
    for (var i=0u;i<u32(foam_settings.hold.w);i++){
        let hit=foam_settings.strikes[i];
        let r=max(0.02,hit.z);
        let d=point-hit.xy;
        let width=max(0.55*r,0.65*spacing);
        let bound=0.74*r+2.7*width;
        if dot(d,d)>bound*bound{continue;}
        let u=hit.w/(2094.395*r*r*r);
        let energy=min(2.0,u*u/(9.81*r));
        let annulus=(length(d)-0.74*r)/width;
        let dilution=min(1.0,0.55*r/width);
        let source=energy*exp(-0.5*annulus*annulus)*dilution*dilution;
        rates+=vec4(0.56,0.41,0.0,0.09)*source/max(0.0001,foam_settings.time_wind.x);
    }
    return rates;
}

fn swash_bed_slope(cell: Cell) -> vec2<f32> {
    let h = cell.heights;
    return vec2(mix(h.y - h.x, h.w - h.z, cell.uv.y),
        mix(h.z - h.x, h.w - h.y, cell.uv.x)) / map.origin_spacing_margin.z;
}

fn swash_drift(slope: vec2<f32>, upward: f32, depth: f32, swash: f32) -> vec2<f32> {
    let speed = min(sqrt(9.81 * swash), max(0.0, upward) / max(0.001, length(slope)));
    return -normalize(slope + vec2(1e-8)) * speed * (1.0 - smoothstep(0.0, 0.27 * swash, depth));
}
