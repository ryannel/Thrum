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
    let forward = vec2(view.unjittered_view_proj[0].w, view.unjittered_view_proj[2].w);
    let centre = view.camera_xyz_time.xz + 11.0 * forward;
    let spacing = 2.55;
    let cell = floor(centre / spacing) + vec2<f32>(f32(instance % 32u), f32(instance / 32u)) - 16.0;
    let seed = spray_hash(cell);
    let point = spacing * (cell + vec2(seed, spray_hash(cell + 17.0)));
    let row = surface_vertex(point, 0u);
    if !row.owned || row.level - row.bed < 10.0 { return blank; }
    let stock = foam_at(point, vec4(0.0), 0.027 * wind + row.current).stocks.y;
    if stock < 0.060 { return blank; }
    let wave = field_at(point, 0.5, row);
    let lifted = vec3(point.x, row.level, point.y) + wave.displacement.xyz;
    let support = crest_support(point, row, water.crest_now);
    let base_j = (1.0 + wave.slope.z) * (1.0 + wave.velocity.w) - wave.slope.w * wave.slope.w;
    let compression = base_j * crest_map_jacobian(lifted.xz, water.crest_now, support);
    let birth = (1.0 - smoothstep(0.48, 0.80, compression))
        * smoothstep(0.17, 0.62, wave.displacement.y / max(water.scatter.w, 0.01));
    let life = mix(0.54, 1.05, seed);
    let progress = fract(view.camera_xyz_time.w / life + seed);
    let age = progress * life;
    let envelope = smoothstep(0.0, 0.17, progress) * (1.0 - smoothstep(0.39, 1.0, progress));
    let coverage = storm * birth * smoothstep(0.060, 0.29, stock) * envelope;
    if coverage < 0.01 { return blank; }
    let origin = lifted + crest_shift(lifted, point, row, row.level, water.crest_now, false) - wave.velocity.xyz * age;
    let drift = (0.24 * wind + row.current) * age;
    let rise = 0.24 + age * (2.9 - 1.45 * age);
    let world = origin + vec3(drift.x, rise, drift.y);
    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.1 { return blank; }
    let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
    let along = normalize(wind);
    let tip = view.view_proj * vec4(world + vec3(along.x, 0.29, along.y), 1.0);
    let projected = tip.xy / max(0.1, tip.w) - clip.xy / clip.w;
    let axis = projected / max(0.0001, length(projected));
    let normal = vec2(-axis.y, axis.x);
    let half_angle = min(vec2(0.021, 0.006), vec2(0.94, 0.27) *
        (0.30 + 0.55 * progress) / clip.w);
    let ndc = corner.x * half_angle.x * axis + corner.y * half_angle.y * normal;
    clip = vec4(clip.xy + ndc * clip.w, clip.zw);
    return SprayVertex(clip, corner, coverage, world, seed);
}

@fragment fn spray_fragment(input: SprayVertex) -> Output {
    let dims = vec2<i32>(textureDimensions(spray_depth));
    let at = clamp(vec2<i32>(input.clip.xy), vec2(0), dims - 1);
    if input.clip.z < textureLoad(spray_depth, at, 0) - 0.000001 { discard; }
    let along = 0.5 + 0.5 * input.local.x;
    let curl = 0.20 * sin(4.0 * along + input.seed * 6.28);
    let width = (0.24 + 0.51 * along) * (1.0 - smoothstep(0.80, 1.0, along));
    let silhouette = 1.0 - smoothstep(0.0, width + 0.01, abs(input.local.y - curl));
    let broken = mix(0.15, 1.0,
        foam_noise(input.local * vec2(4.5, 9.0) + 17.0 * input.seed));
    let cover = 0.52 * input.coverage * broken * silhouette * smoothstep(0.0, 0.17, along);
    if cover < 0.006 { discard; }
    let irradiance = environment_diffuse(vec3(0.0, 1.0, 0.0))
        + water_sun(input.world) * max(0.0, environment_sun_direction().y);
    let mist = vec3(0.81, 0.86, 0.90) * irradiance / 3.14159265;
    let uv = input.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(input.world, uv);
    let lit = (mist * air.transmission + air.scatter) * environment_storage_scale();
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 2.0 * cover));
}
