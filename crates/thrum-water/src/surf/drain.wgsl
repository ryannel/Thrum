// The last four words of each CacheSample can also be read as a
// 128-bit wetting record. Keep masks in u32 even when their bits look
// like a non-finite float.
fn swash_record(first: u32, at: u32) -> vec4<u32> {
    let v = surf_cache[first + at / 3u];
    switch at % 3u {
        case 0u: { return v.current; }
        case 1u: { return v.previous; }
        default: { return vec4(v.film, v.unresolved_throw); }
    }
}

// Find the most recent wet step at or before this point on the circle.
// Include all earlier words, the low part of this word and, on wrap,
// the highest occupied bit in the entire period.
fn wet_interval(bits: vec4<u32>, step: u32) -> u32 {
    let first = vec4(0u, 32u, 64u, 96u);
    let shift = vec4(31u) - min(vec4(31u), vec4(step) - min(first, vec4(step)));
    let past = select(vec4(0u), bits & (vec4(0xffffffffu) >> shift), first <= vec4(step));
    let recent = any(past != vec4(0u));
    let hit_words = select(bits, past, recent);
    let ends = select(vec4(0u), first + vec4(32u) - countLeadingZeros(hit_words), hit_words != vec4(0u));
    let top = max(max(ends.x, ends.y), max(ends.z, ends.w));
    return step + select(129u, 1u, recent) - top;
}

fn draining_cover(bits: vec4<u32>, step: u32, between: f32, drain: f32) -> f32 {
    if all(bits == vec4(0u)) { return 0.; }
    let age = f32(wet_interval(bits, step));
    let next = (step + 1u) % 128u;
    if (bits[next / 32u] & (1u << (next % 32u))) != 0u {
        return mix(inverseSqrt(1. + drain * age), 1., between);
    }
    return inverseSqrt(1. + drain * (age + between));
}

fn drained_row(first: u32, row: u32, cell: u32, p: f32, u: f32, loss: f32) -> f32 {
    let drain = loss / f32(swash_record(first, row).x);
    let step = min(127u, u32(p));
    let left = draining_cover(swash_record(first, row + cell + 1u), step, fract(p), drain);
    let right = draining_cover(swash_record(first, row + cell + 2u), step, fract(p), drain);
    return mix(left, right, u);
}

fn shore_coating(point: vec2<f32>, level: f32, sine: f32, regular: f32) -> f32 {
    let first = arrayLength(&surf_cache) - CAVITY_NODES - COATING_NODES;
    let header = surf_cache[first];
    let track = bitcast<vec4<f32>>(header.current);
    let wave = bitcast<vec4<f32>>(header.previous);
    let strip = bitcast<vec4<f32>>(vec4(header.film, header.unresolved_throw));
    let setup = surf_cache[first + 1u].current;
    if abs(level - bitcast<f32>(setup.z)) >= 0.0001 { return regular; }
    let rel = point - track.xy;
    let s = dot(rel, track.zw) - strip.x;
    let side = dot(rel, vec2(-track.w, track.z));
    let half_width = 0.5 * f32(setup.y - 1u);
    let uv = vec2(s, side) / strip.zw + vec2(0., half_width);
    let edge = min(f32(setup.x - 1u) - uv.x, half_width - abs(uv.y - half_width));
    if s <= 0. || edge <= 0. { return regular; }

    // The inflow already includes the alongshore travel time. Use the
    // phase at its centre, at this draw's clock and in its local frame.
    for (var i = 0u; i < foam_settings.banks.w; i++) {
        let c = column_component(i);
        let dk = c.vector - wave.xy;
        if dot(dk,dk) >= 1e-12 || abs(c.amplitude-wave.z) >= 0.00001 { continue; }
        let offset = track.xy - foam_settings.camera.xy + bitcast<f32>(setup.w) * track.zw;
        let phase = column_phase(c, offset, vec2(0.), 0.);
        let p = 128. * fract(-phase / 6.28318530718 - inlet_shift(water.inlet,side,0.).x);
        let stride = setup.x + 1u;
        let col = min(u32(uv.x), setup.x - 2u);
        let row = 6u + min(u32(uv.y), setup.y - 2u) * stride;
        // Laminar gravity drainage through one excursion length L,
        // dh/dt = -g sin(beta) h^3/(3 nu L). Start with a capillary
        // length of water. Its relative depth weights the smooth area.
        let dt = 6.28318530718 / (128. * wave.w);
        let loss = 2. * 0.0000728 * sine * dt / (3. * 1e-6 * strip.z);
        let a = drained_row(first,row,col,p,fract(uv.x),loss);
        let b = drained_row(first,row+stride,col,p,fract(uv.x),loss);
        let weight = smoothstep(0.,strip.y,s) * smoothstep(0.,2.,f32(setup.x-1u)-uv.x)
            * smoothstep(0.,2.,half_width-abs(uv.y-half_width));
        return mix(regular, mix(a, b, fract(uv.y)), weight);
    }
    return regular;
}
