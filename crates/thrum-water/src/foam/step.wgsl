
fn tent(distance: f32) -> f32 { return max(0.0, 1.0 - abs(distance)); }
fn kernel(distance: f32, diffusion: f32) -> f32 {
    return (1.0 - 2.0 * diffusion) * tent(distance)
        + diffusion * (tent(distance - 1.0) + tent(distance + 1.0));
}

fn carry_coarse_handoff(local: vec2<i32>, relative: vec2<i32>) {
    // Keep the previous window's feather as it moves into the interior.
    // New cells start at the distant estimate. Their contribution grows as
    // the existing shore births and transport build up the local stocks.
    var deficit = coarse_deficit(foam_settings.banks.x, relative);
    if any(relative != local) {
        deficit = max(deficit, 1.0 - foam_edge(vec2<f32>(relative) + 0.5, 1u));
    }
    let fill = foam_settings.time_wind.x / 8.0;
    foam_stocks.coarse_deficit[coarse_deficit_index(foam_settings.banks.y, local)] = max(0.0, deficit - fill);
}

@compute @workgroup_size(8, 8)
fn step_foam(@builtin(global_invocation_id) id: vec3<u32>) {
    let local = vec2<i32>(id.xy);
    if !foam_inside(local) { return; }
    let level = id.z;
    let relative = local + foam_settings.origins[2u + level].xy - foam_settings.origins[level].xy;
    let streak = water.crest_now.anchor_gain.w;
    let wind = foam_settings.time_wind.zw;
    let direction = wind / max(length(wind), 1.0);
    // Match the physical distance across the two transport levels. The
    // biased kernel stretches aged parcels downwind over successive steps.
    let dt = foam_settings.time_wind.x;
    let catch_up = level == 0u && dt > 0.024;
    // Keep the wider offset within the radius for ordinary steps. The
    // fine-level catch-up retains its existing bound with larger movement.
    let reach_limit = select(0.74, 0.95, (foam_settings.hold.z > 0.0) && !catch_up);
    let spread_speed = select(11.0, 15.0, (foam_settings.hold.z > 0.0));
    let reach = min(reach_limit, spread_speed * dt / FOAM_SPACING[level]);
    let offset = reach * streak * direction;
    let radius = select(2, 3, streak > 0.0 || catch_up);
    let weights = select(vec3(0.52, 0.39, 0.09), vec3(0.44, 0.50, 0.06), (foam_settings.hold.z > 0.0));
    var sum = vec4(0.0);
    for (var z = -radius; z <= radius; z++) {
        for (var x = -radius; x <= radius; x++) {
            let at = relative + vec2(x, z);
            if !foam_inside(at) { continue; }
            let source = parcels[foam_index(0u, level, at)];
            let distance = vec2<f32>(f32(x), f32(z)) + source.movement.xy;
            let weight = kernel(distance.x, source.movement.z) * kernel(distance.y, source.movement.z);
            var arrival = weight * source.stocks;
            if streak > 0.0 {
                let fore = distance + offset;
                let aft = distance - offset;
                let forward = kernel(fore.x, source.movement.z) * kernel(fore.y, source.movement.z);
                let backward = kernel(aft.x, source.movement.z) * kernel(aft.y, source.movement.z);
                arrival.z = source.stocks.z * dot(weights, vec3(weight, forward, backward));
            }
            sum += arrival;
        }
    }
    let film = sum.yz / max(1.0, sum.y + sum.z);
    foam_stocks.stocks[foam_index(foam_settings.banks.y, level, local)] = clamp(vec4(sum.x, film, sum.w), vec4(0.0), vec4(1.0));
    if FOAM_HANDOFF && level == 1u {
        carry_coarse_handoff(local, relative);
    }
}

// Beyond the coarse level the surface continues the cover the level holds.
// Measure the open sea's mean stocks in a ring inside the level's edge,
// away from the cells that lose inflow at the window's edge, so the far
// estimator brings the same mean across the blend.
const HELD_INNER: i32 = 16;
const HELD_OUTER: i32 = 64;
var<workgroup> held_sums: array<vec4<f32>, 256>;

@compute @workgroup_size(256)
fn measure_held(@builtin(local_invocation_index) lane: u32) {
    var sum = vec4(0.0);
    let side = foam_settings.window.x;
    let cells = side * side;
    for (var index = lane; index < cells; index += 256u) {
        let at = vec2<i32>(i32(index % side), i32(index / side));
        let edge = min(min(at.x, at.y), min(i32(side) - 1 - at.x, i32(side) - 1 - at.y));
        if edge < HELD_INNER || edge >= HELD_OUTER { continue; }
        let parcel = parcels[foam_index(0u, 1u, at)];
        // Dry cells take no step, and surf has its own far estimator.
        if parcel.movement.z <= 0.0 || parcel.movement.w > 0.001 { continue; }
        sum += vec4(parcel.stocks.xyz, 1.0);
    }
    held_sums[lane] = sum;
    workgroupBarrier();
    for (var stride = 128u; stride > 0u; stride >>= 1u) {
        if lane < stride { held_sums[lane] += held_sums[lane + stride]; }
        workgroupBarrier();
    }
    if lane == 0u {
        let total = held_sums[0];
        let held = select(vec4(0.0), vec4(total.xyz / max(total.w, 1.0), 1.0), total.w >= 64.0);
        foam_stocks.stocks[foam_held_index(foam_settings.banks.y)] = held;
    }
}

// A change of level size (a quality preset or the governor) keeps the stocks the two windows
// share. Each cell of the new window takes the old window's cell at the same world position;
// a cell the old window did not hold starts empty, as a cell entering a moving window does.
@compute @workgroup_size(8, 8)
fn resample_foam(@builtin(global_invocation_id) id: vec3<u32>) {
    let local = vec2<i32>(id.xy);
    if !foam_inside(local) { return; }
    let level = id.z;
    let relative = local + foam_settings.origins[2u + level].xy - foam_settings.origins[level].xy;
    let kept = all(relative >= vec2(0)) && all(relative < vec2(i32(foam_settings.window.y)));
    var stocks = vec4(0.0);
    if kept {
        stocks = foam_stocks.stocks[foam_index(foam_settings.banks.x, level, relative)];
    }
    foam_stocks.stocks[foam_index(foam_settings.banks.y, level, local)] = stocks;
    if FOAM_HANDOFF && level == 1u {
        var deficit = 1.0;
        if kept {
            deficit = foam_stocks.coarse_deficit[coarse_deficit_index(foam_settings.banks.x, relative)];
        }
        foam_stocks.coarse_deficit[coarse_deficit_index(foam_settings.banks.y, local)] = deficit;
    }
    if level == 0u && all(local == vec2(0)) {
        foam_stocks.stocks[foam_held_index(foam_settings.banks.y)] =
            foam_stocks.stocks[foam_held_index(foam_settings.banks.x)];
    }
}
