// Flow bands are a map capability, but chart ownership is local.
fn foam_on_river_chart(body: u32) -> bool {
    return RIVER_FLOW_ENABLED && map.bodies[body].layers.x == 2u;
}

struct CrestBirth {
    stocks: vec4<f32>,
    rate: f32,
}
fn crest_births(point: vec2<f32>, depth: f32, gain: vec4<f32>, wave: FilteredWave,
    old: vec4<f32>, wind: vec2<f32>, dt: f32, level: u32, hull_contact: f32, chart: bool) -> CrestBirth {
    var stocks = old;
    let d = wave.differential;
    let compression = d.x * d.z - d.y * d.y;
    let relative_height = wave.height / max(water.scatter.w, 0.001);
    let crest = smoothstep(-0.08, 0.30, relative_height);
    var ridge_birth = 1.0;
    // Only the most compressed crests break, and they whiten fast, so a
    // gale holds bright caps on open water: about 15% steady cover in
    // the fine level, near the whitecap fractions measured at sea.
    var breaking = smoothstep(0.54, 0.26, compression);
    let shape = water.crest_now;
    if shape.anchor_gain.w > 0.0 && !chart {
        let support = crest_weight(point, depth, gain.x, shape) * (1.0 - hull_contact);
        let displaced = point + wave.horizontal;
        // Sample both sides of the swept ridge footprint before
        // averaging the nonlinear source. Keep the broad crest and
        // neighbouring trough separate even at the coarse level.
        let sweep = 0.5 * dt * 0.32 * wind;
        let front = compression * crest_map_jacobian(displaced + sweep, shape, support);
        let rear = compression * crest_map_jacobian(displaced - sweep, shape, support);
        let swept = 0.5 * (smoothstep(0.64, 0.27, front) + smoothstep(0.64, 0.27, rear));
        breaking = mix(breaking, swept, shape.anchor_gain.w);
        // The young stock is injected on the same tall parts of the
        // compressed ridge the rendered crest rises from.
        let group = crest_group(point, shape).x;
        // A tall compressed face can stay above the height threshold for
        // several metres below the lip. The existing filtered slope finds
        // the turn at its shoulder without another field sample.
        let heading = wind / max(1.0, length(wind));
        let along_face = abs(dot(wave.slope, heading));
        let shoulder = 1.0 - smoothstep(0.09, 0.34, along_face);
        let lip = smoothstep(0.62, 1.16, relative_height) * mix(0.25, 1.7, group)
            * mix(0.18, 1.0, shoulder);
        let exposed = support * shape.anchor_gain.w * (1.0 - smoothstep(0.01, 0.07, stocks.w));
        ridge_birth = mix(1.0, lip, exposed);
        // The bright lip foams briefly before the whitewater becomes
        // the older film carried downwind by the transport kernel.
        var shed_rate = 0.88;
        var retained = 1.0;
        if OPEN_CREST_FOAM && level == 0u && exposed > 0.0 {
            // Behind the breaking ridge the loose film drains, leaving
            // wind-aligned ribbons. Shape the transfer here so an
            // existing ribbon keeps its form through a wind edit.
            let along = dot(point, heading);
            let across = dot(point, vec2(-heading.y, heading.x));
            let ribbon = foam_noise(vec2(0.10 * along, 1.35 * across));
            retained = mix(0.10, 1.0, smoothstep(0.43, 0.73, ribbon));
            shed_rate += 2.4 * (1.0 - breaking);
        }
        let shed = stocks.y * (1.0 - exp(-shed_rate * dt * exposed));
        stocks.y -= shed;
        stocks.z += retained * shed;
    }
    let rate = pow(smoothstep(5.0, 18.0, length(wind)), 1.30) * crest * 3.2 * breaking * ridge_birth;
    return CrestBirth(stocks, rate);
}
