// One short-lived parcel per four-metre world cell in a 128 m window.
// The wrapped index keeps a cell's parcel in place when the camera moves.
@compute @workgroup_size(8, 8)
fn emit_crest_spray(@builtin(global_invocation_id) id: vec3<u32>) {
    let spacing = 4.0;
    let centre = vec2<i32>(floor(foam_settings.camera.xy / spacing));
    let cell = centre + vec2<i32>(id.xy) - i32(SPRAY_SIDE / 2u);
    let wrapped = bitcast<vec2<u32>>(cell) & vec2(SPRAY_SIDE - 1u);
    let slot = wrapped.y * SPRAY_SIDE + wrapped.x;
    let seed = noise_hash(vec2<f32>(cell));
    let point = spacing * (vec2<f32>(cell) + vec2(seed, noise_hash(vec2<f32>(cell) + 17.0)));
    let time = foam_settings.hold.y;
    let old = foam_stocks.spray[slot];
    if old.drift_cover_seed.z > 0.0 && time - old.origin_time.w < spray_life(old.drift_cover_seed.w) &&
        distance(old.origin_time.xz, point) < 16.0 {
        return;
    }

    let shape = water.crest_now;
    let wind = foam_settings.time_wind.zw;
    let storm = smoothstep(12.0, 18.5, length(wind));
    let dt = foam_settings.time_wind.x;
    let roll = noise_hash(vec2<f32>(cell) + floor(67.0 * time) * vec2(0.593, 0.313));
    if shape.anchor_gain.w == 0.0 || storm == 0.0 || roll >= 7.0 * dt * storm { return; }
    let row = map_sample(point);
    if row.body == NO_BODY { return; }
    if foam_on_river_chart(row.body) { return; }
    let depth = select(1e30, row.row.water.x - row.bed, row.has_bed);
    let gains = limit_gains(row.row.gains, depth, water.heights, map.swash.x, map.origin_spacing_margin.w);
    let support = crest_weight(point, depth, gains.x, shape);
    if support < 0.22 { return; }
    let fresh = foam_endpoint(point, 1u, vec4(0.0)).stocks.y;
    if fresh < 0.035 { return; }
    let wave = foam_wave(point, gains, 0.5);
    let displaced = point + wave.horizontal;
    let d = wave.differential;
    let compression = (d.x * d.z - d.y * d.y) * crest_map_jacobian(displaced, shape, support);
    let height = smoothstep(0.21, 0.67, wave.height / max(water.scatter.w, 0.01));
    let breaking = (1.0 - smoothstep(0.51, 0.89, compression)) * height;
    let cover = storm * breaking * smoothstep(0.035, 0.21, fresh);
    if cover < 0.08 { return; }

    let x = max(0.0, (wave.height - 0.30 * shape.crown.x) / (2.18 * shape.crown.x));
    let lift = open_crown_curve(x).x * support * shape.crown.y *
        (0.26 + 0.74 * crest_group(point, shape).x);
    let launch = vec3(displaced.x, row.row.water.x + wave.height + lift, displaced.y) +
        support * crest_harmonics(displaced, point, shape);
    let downwind = 0.41 * wind + row.row.water.yz;
    foam_stocks.spray[slot] = SprayParcel(vec4(launch, time), vec4(downwind, cover, seed));
}
