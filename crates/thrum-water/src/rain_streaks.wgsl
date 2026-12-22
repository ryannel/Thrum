@group(1) @binding(0) var streak_depth: texture_depth_2d;

struct RainStreakVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) world: vec3<f32>,
}

fn streak_hash(n: u32) -> f32 {
    var x = n ^ 0x9e3779b9u;
    x = (x ^ (x >> 16u)) * 0x85ebca6bu;
    x = (x ^ (x >> 13u)) * 0xc2b2ae35u;
    x = x ^ (x >> 16u);
    return f32(x & 0x00ffffffu) / 16777216.0;
}

@vertex fn rain_streak_vertex(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> RainStreakVertex {
    let rain = rain_settings();
    let blank = RainStreakVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0));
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
    if hg > clamp(intensity, 0.0, 1.0) {
        return blank;
    }

    let cell = vec3(24.0, 14.0, 24.0);
    let fall_speed = mix(9.5, 13.5, hs);
    let time = rain.streak.y;
    let wind = vec2(rain.streak.z, rain.streak.w);

    let cam = view.camera_xyz_time.xyz;
    let raw = vec3(
        hx + time * wind.x / cell.x,
        hy - time * fall_speed / cell.y,
        hz + time * wind.y / cell.z,
    );
    let rel = fract(raw - cam / cell) - 0.5;
    let world = cam + rel * cell;

    // Evaluate the exact committed shelter at drop height.
    let exposure = rain_exposure(world.xz, world.y);
    if exposure <= 0.01 {
        return blank;
    }
    // Under a partial shelter (e.g. half-transmitting canopy), pass the matching
    // fraction of drops through using an independent per-drop gate.
    let shelter_gate = streak_hash(instance * 7u + 13u);
    if shelter_gate > exposure {
        return blank;
    }

    let dist = length(world - cam);
    let fade = smoothstep(0.7, 2.2, dist) * (1.0 - smoothstep(10.0, 17.0, dist));
    if fade <= 0.01 {
        return blank;
    }

    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.1 {
        return blank;
    }

    let streak_len = mix(0.32, 0.56, hs);
    let velocity = vec3(wind.x, -fall_speed, wind.y);
    let dir = normalize(velocity);
    let tail_world = world - dir * streak_len;
    let tail_clip = view.view_proj * vec4(tail_world, 1.0);
    if tail_clip.w <= 0.1 {
        return blank;
    }

    let ndc_head = clip.xy / clip.w;
    let ndc_tail = tail_clip.xy / tail_clip.w;
    let delta = ndc_tail - ndc_head;
    let len_ndc = length(delta);
    if len_ndc < 0.0005 {
        return blank;
    }
    let axis = delta / len_ndc;
    let perp = vec2(-axis.y, axis.x);

    // Keep streaks thin and crisp across distance without reading fragment-only view_aux.
    let half_width_ndc = clamp(0.0055 / clip.w, 0.0014, 0.0035);
    let corner = array(
        vec2(0.0, -1.0),
        vec2(1.0, -1.0),
        vec2(0.0, 1.0),
        vec2(0.0, 1.0),
        vec2(1.0, -1.0),
        vec2(1.0, 1.0),
    )[vertex];

    let pos_clip = mix(clip, tail_clip, corner.x);
    let offset_ndc = perp * (corner.y * half_width_ndc);
    let out_clip = vec4(pos_clip.xy + offset_ndc * pos_clip.w, pos_clip.zw);
    let alpha = fade * clamp(intensity, 0.0, 1.0) * mix(0.42, 0.68, hs);
    return RainStreakVertex(out_clip, corner, alpha, mix(world, tail_world, corner.x));
}

@fragment fn rain_streak_fragment(input: RainStreakVertex) -> Output {
    let dims = vec2<i32>(textureDimensions(streak_depth));
    let at = clamp(vec2<i32>(input.clip.xy), vec2(0), dims - 1);
    if input.clip.z < textureLoad(streak_depth, at, 0) - 0.000001 {
        discard;
    }
    let along = smoothstep(0.0, 0.22, input.local.x) * (1.0 - smoothstep(0.55, 1.0, input.local.x));
    let across = 1.0 - smoothstep(0.0, 1.0, abs(input.local.y));
    let cover = input.alpha * along * across;
    if cover < 0.008 {
        discard;
    }
    let irradiance = environment_diffuse(vec3(0.0, 1.0, 0.0))
        + water_sun(input.world) * max(0.0, environment_sun_direction().y);
    let drop_colour = vec3(0.84, 0.88, 0.92) * (irradiance / 3.14159265);
    let uv = input.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(input.world, uv);
    let lit = (drop_colour * air.transmission + air.scatter) * environment_storage_scale();
    return Output(vec4(lit, cover), vec2(0.0), min(1.0, 2.0 * cover));
}
