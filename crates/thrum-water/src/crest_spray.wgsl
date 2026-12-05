@group(1) @binding(0) var spray_depth: texture_depth_2d;

struct SprayVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) coverage: f32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) seed: f32,
}

@vertex fn spray_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> SprayVertex {
    let blank = SprayVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    let parcel = foam_stocks.spray[instance];
    let seed = parcel.drift_cover_seed.w;
    let life = spray_life(seed);
    let age = foam_settings.hold.y - parcel.origin_time.w;
    if age < 0.0 || age >= life || parcel.drift_cover_seed.z == 0.0 { return blank; }
    let progress = age / life;
    let envelope = smoothstep(0.0, 0.12, progress) * (1.0 - smoothstep(0.55, 1.0, progress));
    let coverage = parcel.drift_cover_seed.z * envelope;
    if coverage < 0.01 { return blank; }
    let velocity = parcel.drift_cover_seed.xy;
    let drift = velocity * age;
    let rise = 0.18 + age * (5.0 - 2.2 * age);
    let world = parcel.origin_time.xyz + vec3(drift.x, rise, drift.y);
    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.1 { return blank; }
    let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
    let along = normalize(velocity + vec2(0.00001));
    let tip = view.view_proj * vec4(world + vec3(along.x, 0.29, along.y), 1.0);
    let projected = tip.xy / max(0.1, tip.w) - clip.xy / clip.w;
    let axis = projected / max(0.0001, length(projected));
    let normal = vec2(-axis.y, axis.x);
    let half_angle = min(vec2(0.025, 0.009), vec2(1.55, 0.55) *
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
    let cover = 0.76 * input.coverage * broken * silhouette * smoothstep(0.0, 0.17, along);
    if cover < 0.006 { discard; }
    let irradiance = environment_diffuse(vec3(0.0, 1.0, 0.0))
        + water_sun(input.world) * max(0.0, environment_sun_direction().y);
    let mist = vec3(0.81, 0.86, 0.90) * irradiance / 3.14159265;
    let uv = input.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(input.world, uv);
    let lit = (mist * air.transmission + air.scatter) * environment_storage_scale();
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 2.0 * cover));
}
