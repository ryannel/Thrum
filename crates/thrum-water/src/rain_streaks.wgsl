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
    let size = clamp(record.head_size.w / 3.0, 0.0, 1.0);
    let age = record.phase.x;
    let origin_bits = bitcast<vec3<u32>>(record.head_size.xyz);
    let key = origin_bits.x ^ (origin_bits.y * 1597u) ^ (origin_bits.z * 8663u);
    let seed = streak_hash(key);
    let normal = record.tail_weight.xyz;
    // Keep a fraction of the incoming tangent momentum. Both the lip
    // and ejecta inherit this motion, even after a change of wind.
    let direction = normalize(vec3(record.phase.y, -1.0, record.phase.w));
    let carry = (direction - normal * dot(direction, normal)) * mix(0.18, 0.35, size);
    let axis = select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(normal.y) > 0.9);
    let x = normalize(cross(axis, normal));
    let z = cross(normal, x);
    let base = record.head_size.xyz + normal * 0.0015;
    if part == 0.0 {
        // The small sheet ejected at contact rises out of the receiver's
        // tangent plane and breaks up before the secondary drops fall back.
        let water = smoothstep(0.0, 0.004, record.phase.z);
        let life = mix(0.034, 0.065, water);
        let t = clamp(age / life, 0.0, 1.0);
        let lift = (4.0 * t * (1.0 - t)) * mix(0.003, 0.010, water);
        let radius = mix(0.62, 1.0, size) * (0.004 + 0.023 * t);
        let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
            vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
        let p = base + normal * lift + carry * (age * 0.55) + radius * (corner.x * x + corner.y * z);
        let opacity = record.tail_weight.w * mix(0.25, 0.74, water) * (1.0 - smoothstep(0.27, 1.0, t));
        return RainStreakVertex(view.view_proj * vec4(p, 1.0), corner, opacity, p, 1.0 + seed);
    }
    let bead = key + u32(part) * 5u;
    let theta = 6.2831853 * ((part + 0.72 * streak_hash(bead)) / (rain.events.w - 1.0) + seed);
    let lateral = cos(theta) * x + sin(theta) * z;
    let height = mix(0.42, 0.90, streak_hash(bead + 1u)) * mix(0.72, 1.0, size);
    let spread = mix(0.55, 1.32, streak_hash(bead + 2u)) * mix(0.10, 0.28, size);
    let launch = normal * height + lateral * spread + carry;
    let t0 = max(0.0, age - 0.012);
    let g = vec3(0.0, -4.905, 0.0);
    let tip = base + (launch + g * age) * age;
    let tail = base + (launch + g * t0) * t0;
    let fade = (1.0 - smoothstep(0.065, 0.12, age)) * smoothstep(0.0, 0.002, dot(tip - base, normal));
    return streak_segment(rain.weather_size.zw, vertex, tip, tail, fade * record.tail_weight.w * mix(0.43, 0.94, size),
        mix(0.002, 0.004, size), rain.wind.w * 0.6);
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
    let intensity = rain.streak.x;
    if intensity <= 0.0 {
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

    let cell = vec3(24.0, 14.0, 24.0);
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

    var exposure = 0.0;
    if spatial {
        let tile = rain_tile(rain, world.xz);
        if tile.x <= 0.0 || world.y < tile.z { return blank; }
        exposure = rain_slanted(rain, world, fall_speed);
        let remainder = rain_remaining(rain, world.xz, tile.x * exposure);
        let density = min(1.0, tile.w * (3600.0 / 60.0)) * remainder / tile.x;
        if hg >= density { return blank; }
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
    let fade = smoothstep(0.7, 2.2, dist) * (1.0 - smoothstep(10.0, 17.0, dist));
    if fade <= 0.01 {
        return blank;
    }

    let velocity = vec3(wind.x, -fall_speed, wind.y);
    let shutter = select(mix(0.32, 0.56, hs) / length(velocity), rain.events.z, spatial);
    let tail = world - velocity * shutter;
    let alpha = fade * select(clamp(intensity, 0.0, 1.0) * mix(0.42, 0.68, hs),
                              mix(0.14, 0.30, hs), spatial);
    return streak_segment(rain.weather_size.zw, vertex, world, tail, alpha, 0.0055, rain.wind.w);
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
        let r = length(input.local);
        let theta = atan2(input.local.y, input.local.x + 0.00001);
        let offset = input.lip * 6.2831853;
        let lobes = floor(5.0 + 5.0 * fract(input.lip * 23.0));
        let scallop = sin(theta * lobes + offset);
        let wave = sin(theta * 3.0 - offset * 2.0);
        let crest = sin(theta * (lobes + 4.0) - offset);
        let rim = abs(r - 0.66 - 0.046 * scallop - 0.064 * wave - 0.029 * crest);
        let strength = clamp(0.63 + 0.32 * scallop + 0.26 * crest - 0.27 * wave, 0.12, 1.0);
        cover = input.alpha * (1.0 - smoothstep(0.04, 0.27, rim)) * strength;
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
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 2.0 * cover));
}
