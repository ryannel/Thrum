@group(1) @binding(0) var streak_depth: texture_depth_2d;

struct RainEvent {
    head_size: vec4<f32>,
    tail_weight: vec4<f32>,
    phase: vec4<f32>,
}
@group(3) @binding(19) var<storage, read> rain_events: array<RainEvent>;

struct RainStreakVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) world: vec3<f32>,
    // Zero for a streak, negative for a bead, positive for the sheet's seed.
    @location(3) @interpolate(flat) lip: f32,
}

fn streak_hash(n: u32) -> f32 {
    var x = n ^ 0x9e3779b9u;
    x = (x ^ (x >> 16u)) * 0x85ebca6bu;
    x = (x ^ (x >> 13u)) * 0xc2b2ae35u;
    x = x ^ (x >> 16u);
    return f32(x & 0x00ffffffu) / 16777216.0;
}

fn streak_segment(extent: vec2<f32>, vertex: u32, world: vec3<f32>, tail: vec3<f32>,
                  alpha: f32, width: f32, camera_shutter: f32) -> RainStreakVertex {
    let blank = RainStreakVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    let head_clip = view.view_proj * vec4(world, 1.0);
    var tail_clip = view.view_proj * vec4(tail, 1.0);
    if camera_shutter > 0.0 {
        let before = view.previous_view_proj * vec4(tail, 1.0);
        let same = view.unjittered_view_proj * vec4(tail, 1.0);
        tail_clip += (before - same) * camera_shutter;
    }
    if min(head_clip.w, tail_clip.w) <= 0.1 { return blank; }
    // Measure both axes in equal units. A bead at the apex of its arc
    // still has a diameter when the shutter projects it to a point.
    let pixels = extent * 0.5;
    let delta = (tail_clip.xy / tail_clip.w - head_clip.xy / head_clip.w) * pixels;
    let distance = length(delta);
    let axis = select(vec2(0.0, 1.0), delta / max(0.0001, distance), distance > 0.0001);
    let perp = vec2(-axis.y, axis.x);
    let corner = array(vec2(0.0, -1.0), vec2(1.0, -1.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
    let pos = mix(head_clip, tail_clip, corner.x);
    let radius = clamp(width * pixels.y / pos.w, 0.9, max(1.0, 0.0045 * pixels.y));
    let extension = max(0.0, radius - 0.5 * distance);
    let offset = perp * (corner.y * radius) + axis * ((corner.x * 2.0 - 1.0) * extension);
    return RainStreakVertex(vec4(pos.xy + offset / pixels * pos.w, pos.zw), corner, alpha,
        mix(world, tail, corner.x), 0.0);
}

fn rain_contact(rain: RainSurface, vertex: u32, index: u32) -> RainStreakVertex {
    let count = u32(rain.events.x);
    if index < count {
        let record = rain_events[index];
        let head = record.head_size.xyz;
        let size = clamp(record.head_size.w / 3.0, 0.0, 1.0);
        let fade = smoothstep(0.25, 0.72, length(head - view.camera_xyz_time.xyz));
        let alpha = fade * record.tail_weight.w * mix(0.12, 0.36, size);
        return streak_segment(rain.weather_size.zw, vertex, head, record.tail_weight.xyz, alpha, mix(0.0012, 0.0035, size),
            rain.wind.w * record.phase.z);
    }
    let segments = u32(rain.events.w);
    let record = rain_events[count + (index - count) / segments];
    let part = f32((index - count) % segments);
    let age = record.phase.x;
    let origin_bits = bitcast<vec3<u32>>(record.head_size.xyz);
    let key = origin_bits.x ^ (origin_bits.y * 1597u) ^ (origin_bits.z * 8663u);
    // Moving contacts keep a body-local birth seed as the boat translates
    // and turns. Static contacts retain their original world-space key.
    let seed = select(streak_hash(key), -1.0 - record.phase.z, record.phase.z < 0.0);
    let normal = record.tail_weight.xyz;
    let incident = vec3(record.phase.y, -1.0, record.phase.w);
    // Velocity components are in units of terminal fall speed. A gust
    // across flat paving adds sideways spray without weakening the
    // downward strike. On a wall the gust itself supplies the impulse.
    let strike = max(0.0, -dot(incident, normal));
    let size = clamp((record.head_size.w - 1.7) / 2.3, 0.0, 1.0);
    let carry = (incident + normal * strike) * mix(0.19, 0.33, size);
    let wet = smoothstep(0.0, 0.003, record.phase.z);
    let impulse = min(1.25, strike * mix(0.66, 1.0, size));
    let axis = select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(normal.y) > 0.9);
    let x = normalize(cross(axis, normal));
    let z = cross(normal, x);
    let base = record.head_size.xyz + normal * 0.0007;
    if part == 0.0 {
        // A thin rising sheet catches the sky on the far rim. Its
        // footprint widens early, then breaks up before the spray falls.
        let life = mix(0.040, 0.052, wet) * mix(0.75, 1.14, seed);
        let t = clamp(age / life, 0.0, 1.0);
        let lift = impulse * (4.0 * t * (1.0 - t)) * mix(0.006, 0.010, wet);
        let radius = impulse * (0.003 + mix(0.023, 0.029, wet) * sqrt(t));
        let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
            vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
        let eye = view.camera_xyz_time.xyz - base;
        let towards = vec2(dot(eye, x), dot(eye, z));
        let facing = towards / max(0.01, length(towards));
        let azimuth = seed * 6.2831853;
        let scatter = vec2(cos(azimuth), sin(azimuth));
        let tilted = facing + vec2(dot(carry, x), dot(carry, z)) + 0.41 * scatter;
        let v = select(scatter, tilted / max(0.01, length(tilted)), length(tilted) > 0.01);
        let p = base + normal * lift + carry * (age * 0.55) + radius * (corner.x * x + corner.y * z);
        let uv = vec2(dot(corner, v), dot(corner, vec2(-v.y, v.x)));
        let opacity = record.tail_weight.w * impulse * mix(0.55, 0.69, wet) * (1.0 - smoothstep(0.16, 1.0, t));
        return RainStreakVertex(view.view_proj * vec4(p, 1.0), uv, opacity, p, 1.0 + seed);
    }
    let bead = key + u32(part) * 7u;
    let theta = 6.2831853 * streak_hash(bead);
    let lateral = cos(theta) * x + sin(theta) * z;
    let height = mix(0.42, 1.22, streak_hash(bead + 1u)) * mix(0.92, 1.0, wet) * impulse;
    let spread = mix(0.16, 0.54, streak_hash(bead + 2u)) * mix(0.68, 1.0, impulse);
    let launch = normal * height + lateral * spread + carry;
    let t0 = max(0.0, age - 0.009);
    let g = vec3(0.0, -4.905, 0.0);
    let tip = base + (launch + g * age) * age;
    let tail = base + (launch + g * t0) * t0;
    let fade = (1.0 - smoothstep(0.057, 0.12, age)) * smoothstep(0.0, 0.002, dot(tip - base, normal));
    let fraction = streak_hash(bead + 3u);
    let opacity = mix(0.14, 0.84, fraction) * mix(0.91, 1.0, wet);
    var bead_vertex = streak_segment(rain.weather_size.zw, vertex, tip, tail, fade * record.tail_weight.w * opacity,
        mix(0.0012, 0.0029, fraction) * mix(0.40, 1.0, impulse), rain.wind.w * 0.48);
    bead_vertex.lip = -1.0;
    return bead_vertex;
}

// Distant streaks sparsely sample the volume. Count their contacts on
// the receiving surface instead, where foreshortening concentrates many
// more hits per pixel. One 1/64-rate bin supplies sixteen births per second
// over 1024 m². Stagger them, anchor them to the world and fade before wrap.
fn rain_surface_spray(rain: RainSurface, vertex: u32, bin: u32) -> RainStreakVertex {
    let blank = RainStreakVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    let phase = rain.streak.y * 16.0 + streak_hash(bin * 5u + 17u);
    let age = fract(phase) * 0.0625;
    let seed = bin * 1597u + u32(floor(phase)) * 8663u;
    let cell = 32.0;
    let place = vec2(streak_hash(seed), streak_hash(seed + 1u));
    let centre = rain.local_field.xy + 0.5 * rain.local_field.z;
    let p = cell * (place + round(centre / cell - place));
    let fade = 1.0 - smoothstep(9.0, 15.95, length(p - centre));
    if fade <= 0.001 { return blank; }
    let tile = rain_tile(rain, p);
    let rate = (f32(bin) + streak_hash(seed + 2u)) * rain.streak.x;
    if rate >= rain_remaining(rain, p, tile.x * tile.y) { return blank; }
    let base = vec3(p.x, tile.z, p.y);
    if rain.moving.y > 0.0 && rate >= rain_remaining(rain, p, tile.x * tile.y * rain_moving(rain,base,rain.wind.z)) { return blank; }
    let clip = view.view_proj * vec4(base, 1.0);
    if clip.w <= 0.1 || any(abs(clip.xy) > vec2(clip.w * 1.05 + 0.18)) { return blank; }

    // One unresolved jet on the same short arc as the close spray.
    let size = streak_hash(seed + 3u);
    let lift = mix(0.48, 1.08, size);
    let along = rain.streak.zw * (0.25 / max(0.1, rain.wind.z));
    let angle = 6.2831853 * streak_hash(seed + 4u);
    let side = along + 0.22 * vec2(cos(angle), sin(angle));
    let launch = vec3(side.x, lift, side.y);
    let g = vec3(0.0, -4.905, 0.0);
    let t0 = max(0.0, age - 0.014);
    let tip = base + (launch + g * age) * age;
    let tail = base + (launch + g * t0) * t0;
    let opacity = fade * mix(0.38, 0.94, size) * (1.0 - smoothstep(0.028, 0.0625, age));
    var jet = streak_segment(rain.weather_size.zw, vertex, tip, tail, opacity,
        mix(0.0065, 0.015, size), rain.wind.w * 0.32);
    jet.lip = -1.0;
    return jet;
}

@vertex fn rain_streak_vertex(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> RainStreakVertex {
    let rain = rain_settings();
    let spatial = rain.tiles.x > 0.0;
    if spatial && instance >= u32(rain.events.y) {
        return rain_contact(rain, vertex, instance - u32(rain.events.y));
    }
    let blank = RainStreakVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    if spatial {
        let start = 3u * (u32(rain.events.y) / 4u);
        if instance >= start { return rain_surface_spray(rain, vertex, instance - start); }
    }
    let intensity = rain.streak.x;
    if !spatial && intensity <= 0.0 {
        return blank;
    }
    let hx = streak_hash(instance * 5u + 1u);
    let hy = streak_hash(instance * 5u + 2u);
    let hz = streak_hash(instance * 5u + 3u);
    let hs = streak_hash(instance * 5u + 4u);
    let hg = streak_hash(instance * 5u + 5u);

    // Thin drop count smoothly with committed rain intensity.
    if !spatial && hg > clamp(intensity, 0.0, 1.0) {
        return blank;
    }

    // Sample the nearby volume at close to the incident count per m² s.
    // The more distant volume represents only unresolved rain. Keep both
    // populations fixed in the world and fade before a cell can wrap.
    let nearby = vec3(11.5, 8.0, 11.5);
    let outer = instance % 3u == 2u;
    let cell = select(vec3(24.0, 14.0, 24.0), select(nearby, vec3(28.0, 16.0, 28.0), outer), spatial);
    let fall_speed = select(mix(9.5, 13.5, hs), rain.wind.z * mix(0.82, 1.18, hs), spatial);
    let time = rain.streak.y;
    let wind = vec2(rain.streak.z, rain.streak.w);

    let cam = view.camera_xyz_time.xyz;
    let shift = select(time * wind, rain.wind.xy, spatial);
    let raw = vec3(
        hx + shift.x / cell.x,
        hy - time * fall_speed / cell.y,
        hz + shift.y / cell.z,
    );
    let rel = fract(raw - cam / cell) - 0.5;
    let world = cam + rel * cell;

    var coverage = 1.0;
    var exposure = 0.0;
    if spatial {
        let clip = view.view_proj * vec4(world, 1.0);
        if clip.w <= 0.1 || any(abs(clip.xy) > vec2(clip.w * 1.05 + 0.55)) { return blank; }
        let p = abs(rel * cell / nearby);
        let inside = 1.0 - smoothstep(0.35, 0.49, max(p.x, max(p.y, p.z)));
        let edge = max(abs(rel.x), max(abs(rel.y), abs(rel.z)));
        coverage = select(inside, (1.0 - inside) * (1.0 - smoothstep(0.38, 0.49, edge)), outer);
        if coverage <= 0.001 { return blank; }
        // The same threshold tests both the weather and what remains
        // after inclined shelter and the near tracks. No second thinning.
        let rate = (f32(instance / 3u) + hg) * rain.streak.x;
        let tile = rain_tile(rain, world.xz);
        if rate >= tile.x || world.y < tile.z { return blank; }
        exposure = 1.0;
        if world.y < rain.region.w && all(rain.grid.xy > vec2(0.0)) {
            if all(rain.streak.zw == vec2(0.0)) {
                exposure = rain_calm(rain, world.xz, world.y);
            } else {
                exposure = rain_intervals(world,rain.streak.zw / fall_speed,
                    vec4f(rain.canopy.xyz,rain.region.w),rain.grid.xy,u32(rain.tiles.w));
            }
        }
        if rain.moving.y > 0.0 { exposure *= rain_moving(rain,world,fall_speed); }
        let remainder = rain_remaining(rain, world.xz, tile.x * exposure);
        if rate >= remainder { return blank; }
    } else {
        exposure = rain_calm(rain, world.xz, world.y);
    }
    if exposure <= 0.01 {
        return blank;
    }
    // Under a partial shelter (e.g. half-transmitting canopy), pass the matching
    // fraction of drops through using an independent per-drop gate.
    let shelter_gate = streak_hash(instance * 7u + 13u);
    if !spatial && shelter_gate > exposure {
        return blank;
    }

    let dist = length(world - cam);
    let fade = coverage * smoothstep(0.7, 2.2, dist) * (1.0 - smoothstep(10.0, 17.0, dist));
    if fade <= 0.01 {
        return blank;
    }

    let velocity = vec3(wind.x, -fall_speed, wind.y);
    let shutter = select(mix(0.32, 0.56, hs) / length(velocity), rain.events.z, spatial);
    let tail = world - velocity * shutter;
    let alpha = fade * select(clamp(intensity, 0.0, 1.0) * mix(0.42, 0.68, hs),
                              mix(0.075, 0.28, hs * hs), spatial);
    let width = select(0.0055, mix(0.0016, 0.0040, hs), spatial);
    return streak_segment(rain.weather_size.zw, vertex, world, tail, alpha, width, rain.wind.w);
}

@fragment fn rain_streak_fragment(input: RainStreakVertex) -> Output {
    let dims = vec2<i32>(textureDimensions(streak_depth));
    let at = clamp(vec2<i32>(input.clip.xy), vec2(0), dims - 1);
    if input.clip.z < textureLoad(streak_depth, at, 0) - 0.000001 {
        discard;
    }
    let along = smoothstep(0.0, 0.22, input.local.x) * (1.0 - smoothstep(0.55, 1.0, input.local.x));
    let across = 1.0 - smoothstep(0.0, 1.0, abs(input.local.y));
    var cover = input.alpha * along * across;
    if input.lip > 0.0 {
        let p = input.local;
        let r = length(p);
        let u = p / max(r, 0.01);
        let distortion = (input.lip - 1.5) * 0.18 * (u.y * u.y - u.x * u.x);
        let edge = abs(r - 0.68 - distortion);
        let near = mix(0.14, 0.60, fract(input.lip * 17.0));
        let arc = clamp(max(0.0, -u.x) + near * max(0.0, u.x) + distortion, 0.0, 1.0);
        cover = input.alpha * (1.0 - smoothstep(0.0, 0.21, edge)) * arc * arc;
    } else if input.lip < 0.0 {
        let cap = vec2(2.0 * input.local.x - 1.0, input.local.y);
        cover = input.alpha * (1.0 - smoothstep(0.0, 1.0, dot(cap, cap)));
    }
    if cover < 0.008 {
        discard;
    }
    let irradiance = environment_diffuse(vec3(0.0, 1.0, 0.0))
        + water_sun(input.world) * point_sun_visibility(input.world) * max(0.0, environment_sun_direction().y);
    let drop_colour = vec3(0.84, 0.88, 0.92) * (irradiance / 3.14159265);
    let uv = input.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(input.world, uv);
    let lit = (drop_colour * air.transmission + air.scatter) * environment_storage_scale();
    // The motion buffer follows the surface behind the drop. As with
    // crest spray, reject that history even for thin, translucent edges.
    // Otherwise temporal reconstruction squares the apparent coverage.
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 3.0 * sqrt(cover)));
}
