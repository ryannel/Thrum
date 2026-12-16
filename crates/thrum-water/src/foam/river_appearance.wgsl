// Only the small convolution kernel rotates with the current. Rotating
// the whole coordinate would drag remote water through the bend.
fn river_foam_grain(point: vec2<f32>, direction: vec2<f32>, fine: vec2<f32>) -> vec4<f32> {
    let cluster_field = foam_noise(point * 3.5 + vec2(19.7,5.3));
    let grain = point * 11.6 + vec2(1.18,-0.83)*cluster_field;
    let along = direction * 0.87;
    let thread = 0.27 * foam_noise(grain - along)
        + 0.46 * foam_noise(grain)
        + 0.27 * foam_noise(grain + along);
    // Renew both edges and openings on the same pair of material readings.
    // Successive scales lose contrast when a pixel covers their spacing.
    var pores = 0.5;
    var bubbles = 0.5;
    if fine.x>0.0 {
        let q = vec2(0.8*point.x-0.6*point.y,0.6*point.x+0.8*point.y);
        pores = foam_noise(38.0*q+vec2(1.68*thread,1.31*cluster_field));
        if fine.y>0.0 {
            bubbles=foam_noise(121.0*point+vec2(1.8*pores,0.7*thread));
        }
    }
    return vec4(thread,cluster_field,pores,bubbles);
}

fn river_foam_cover(stocks: vec4<f32>, point: vec2<f32>, current: vec2<f32>, track: vec4<f32>, footprint: f32) -> f32 {
    let cover = clamp(stocks.y + 0.16 * stocks.z, 0.0, 1.0);
    if cover < 0.0001 { return 0.0; }

    // Phase is continuous across the chart but varies from one part of a
    // trail to another. A reading changes its seed only at zero weight.
    var span = water.carriage.y;
    var clock = vec2(water.carriage.x, water.carriage.z);
    if track.w < 0.0 {
        // Keep the distance a lace reading covers in a sheared current
        // within the chart's bound on spatial deformation.
        span = min(span, track.z);
        let cycles = water.carriage.w / span;
        clock = vec2(fract(cycles), floor(cycles) % 256.0);
    }
    let phase = clock.x + 2.0 * foam_noise(point * 0.23 + vec2(27.0, 45.0));
    let reading = carried_points(point, current, vec2(phase, span));
    let cycle = u32(clock.y + floor(phase));
    let other = cycle + u32(fract(phase) >= 0.5);
    let direction = current / max(0.05, length(current));
    let fine = 1.0-smoothstep(vec2(0.009,0.003),vec2(0.044,0.014),vec2(footprint));
    let a = river_foam_grain(reading.first + foam_renewal(cycle, 11.0), direction, fine);
    let b = river_foam_grain(reading.second + foam_renewal(other, 32.0), direction, fine);
    // Renew the noise before taking the thread and opening contours.
    // Blending finished strands instead makes both sets turn translucent.
    let weights = vec2(reading.weight, 1.0 - reading.weight);
    let noise = 0.5 + (mix(b, a, reading.weight) - 0.5) * inverseSqrt(dot(weights, weights));
    let amount = sqrt(cover);
    let edges = noise.x + dot(noise.zw-0.5, fine*vec2(0.33,0.19));
    let width = 0.032 + 0.119*amount;
    let blur = clamp(1.75*footprint,0.014,0.095);
    let threads = 1.0-smoothstep(width-blur,width+blur,abs(edges-0.48));
    let rim=0.76 - 0.65*amount;
    let groups = smoothstep(rim,rim+0.15+0.17*amount,noise.y+0.18*(noise.z-0.5)*fine.x);
    // Smaller cells open first in older, less densely packed film.
    let open = 0.40 + 0.15*clamp(stocks.z/max(0.001,stocks.y+stocks.z),0.0,1.0);
    let pores = smoothstep(open-0.08,open+0.10,noise.z+0.32*(noise.w-0.5)*fine.y);
    let packing = mix(0.68,0.14+0.86*pores,fine.x);
    let resolved = amount * threads * groups * packing;
    let average = 0.22 * cover;
    let antialias = smoothstep(0.038,0.19,footprint);
    return mix(resolved,average,antialias)*smoothstep(0.014,0.063,cover);
}
