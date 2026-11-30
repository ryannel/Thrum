@group(1) @binding(0) var spray_depth: texture_depth_2d;

struct SprayVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) coverage: f32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) seed: f32,
}

fn spray_hash(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2(39.81, 71.39))) * 1739.17);
}

@vertex fn spray_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> SprayVertex {
    let blank = SprayVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    let wind = foam_settings.time_wind.zw;
    let storm = smoothstep(12.0, 18.5, length(wind));
    if storm == 0.0 { return blank; }
    let cell = floor(view.camera_xyz_time.xz / 1.25) + vec2<f32>(f32(instance % 32u), f32(instance / 32u)) - 16.0;
    let seed = spray_hash(cell);
    let point = 1.25 * (cell + vec2(seed, spray_hash(cell + 17.0)));
    let row = surface_vertex(point, 0u);
    if !row.owned || row.level - row.bed < 10.0 { return blank; }
    let stock = foam_at(point, vec4(0.0), 0.027 * wind + row.current).stocks.y;
    if stock < 0.18 { return blank; }
    let wave = field_at(point, 0.5, row);
    let lifted = vec3(point.x, row.level, point.y) + wave.displacement.xyz;
    let support = crest_support(point, row, water.crest_now);
    let base_j = (1.0 + wave.slope.z) * (1.0 + wave.velocity.w) - wave.slope.w * wave.slope.w;
    let compression = base_j * crest_map_jacobian(lifted.xz, water.crest_now, support);
    let birth = (1.0 - smoothstep(0.46, 0.75, compression))
        * smoothstep(0.12, 0.48, wave.displacement.y / max(water.scatter.w, 0.01));
    let life = mix(0.34, 0.66, seed);
    let progress = fract(view.camera_xyz_time.w / life + seed);
    let age = progress * life;
    let envelope = smoothstep(0.0, 0.17, progress) * (1.0 - smoothstep(0.39, 1.0, progress));
    let coverage = storm * birth * smoothstep(0.18, 0.60, stock) * envelope;
    if coverage < 0.01 { return blank; }
    let origin = lifted + crest_shift(lifted, point, row, water.crest_now) - wave.velocity.xyz * age;
    let drift = (0.18 * wind + row.current) * age;
    let rise = 0.09 + age * (1.8 - 1.1 * age);
    let world = origin + vec3(drift.x, rise, drift.y);
    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.1 { return blank; }
    let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
    let half_angle = min(vec2(0.014, 0.012), vec2(0.62, 0.30) *
        (0.24 + 0.5 * progress) / clip.w);
    clip = vec4(clip.xy + corner * half_angle * clip.w, clip.zw);
    return SprayVertex(clip, corner, coverage, world, seed);
}

@fragment fn spray_fragment(input: SprayVertex) -> Output {
    let dims = vec2<i32>(textureDimensions(spray_depth));
    let at = clamp(vec2<i32>(input.clip.xy), vec2(0), dims - 1);
    if input.clip.z < textureLoad(spray_depth, at, 0) - 0.000001 { discard; }
    let tip = dot(input.local, input.local);
    let broken = mix(0.40, 1.0, foam_noise(5.0 * input.local + 17.0 * input.seed));
    let cover = 0.48 * input.coverage * broken * (1.0 - smoothstep(0.08, 1.0, tip));
    if cover < 0.006 { discard; }
    let lit = vec3(0.28, 0.36, 0.44) + 0.16 * water_sun(input.world);
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 2.0 * cover));
}
