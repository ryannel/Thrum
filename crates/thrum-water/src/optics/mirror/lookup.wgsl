@group(3) @binding(42) var mirror_colour: texture_2d_array<f32>;
@group(3) @binding(44) var mirror_sampler: sampler;
@group(3) @binding(45) var<storage, read> mirrors: MirrorStorage;

const MIRROR_LEVEL_REACH: f32 = 1.0;

fn mirror_slot(level: f32, hollows: bool) -> i32 {
    var best = -1;
    var difference = 2.0;
    for (var slot = 0u; slot < 2u; slot++) {
        if mirrors.state.levels[slot + 2u] == 0.0 || (mirrors.state.hollows[slot] != 0u) != hollows { continue; }
        let offset = level - mirrors.state.levels[slot];
        let accepts = select(abs(offset) <= MIRROR_LEVEL_REACH, offset >= -0.001 && offset <= 0.05, hollows);
        if accepts && abs(offset) < difference {
            best = i32(slot);
            difference = abs(offset);
        }
    }
    return best;
}

fn mirror_band_weight(slot: i32, level: f32) -> f32 {
    return 1.0 - smoothstep(0.04, 0.05, level - mirrors.state.levels[u32(slot)]);
}

// On a graded sheet the candidate mirror can drop out between adjacent
// samples. Fade to the local reflection paths before that happens.
fn mirror_surface_weight(slot: i32, level: f32, hollows: bool) -> f32 {
    if hollows { return mirror_band_weight(slot, level); }
    let departure = abs(level - mirrors.state.levels[u32(slot)]);
    return 1.0 - smoothstep(0.10, MIRROR_LEVEL_REACH, departure);
}

// Only a still plane shares the surface motion vector. A moving source
// invalidates correspondence where either of its last two poses can be seen.
fn mirror_reactivity(slot: i32, pixel: vec2<f32>, height: f32, slope: f32, foam: f32, fallback: f32) -> f32 {
    let layer = u32(slot);
    if mirrors.state.history[layer].state.y == 0u { return fallback; }
    let departure = max(smoothstep(0.001, 0.035, slope), smoothstep(0.001, 0.015, abs(height - mirrors.state.levels[layer])));
    if departure == 1.0 { return fallback; }
    for (var index = 0u; index < mirrors.state.history[layer].state.x; index++) {
        let hull = mirrors.state.history[layer].hulls[index];
        if all(pixel >= hull.xy) && all(pixel < hull.zw) { return 1.0; }
    }
    // Preserve history on both sides of the reflected silhouette so the
    // main reconstruction can resolve the secondary raster's jitter.
    return mix(foam, fallback, departure);
}

fn mirror_inside(uv: vec2<f32>) -> bool {
    return all(uv >= vec2(0.0)) && all(uv < vec2(1.0));
}

fn mirror_light_from(mirror_depth: texture_2d_array<f32>,
    slot: i32, surface: vec3<f32>, surface_normal: vec3<f32>, moments: vec3<f32>, depth: f32,
    minimum_band_lod: f32,
) -> vec4<f32> {
    let record = mirrors.state.records[u32(slot)];
    let level = mirrors.state.levels[u32(slot)];
    let flat = vec3(surface.x, level, surface.z);
    let rms = sqrt(max(0.0, moments.x + moments.z));
    // At the onset of a ripple, a full ray correction can cross the entire
    // reflected skyline at once. Introduce the angular spread and resolved
    // tilt together as the optical footprint grows.
    let ripple = smoothstep(0.001, 0.035, max(rms, length(surface_normal.xz)));
    let slope = rms * ripple;
    let covariance = moments * (ripple * ripple);
    // Once the footprint spans many wave normals, centre its broad lobe
    // close to the level reflection. Keep the resolved ray in the breeze.
    let broad = smoothstep(0.045, 0.18, slope);
    let n = normalize(mix(vec3(0.0, 1.0, 0.0), surface_normal, ripple * (1.0 - 0.92 * broad)));
    let band = mirrors.state.hollows[u32(slot)] != 0u;
    let world = select(mix(flat, surface, ripple * (1.0 - 0.86 * broad)), surface, band);
    let incident = normalize(world - view.camera_xyz_time.xyz);
    let ray = reflect(incident, n);
    if ray.y <= 0.0 { return vec4(0.0); }
    var uv = mirror_uv(record, flat);
    if !mirror_inside(uv) { return vec4(0.0); }
    var along = length(world - view.camera_xyz_time.xyz);
    if abs(world.y - level) > 0.0001 || dot(n.xz, n.xz) > 0.00000001 {
        for (var i = 0u; i < 2u; i++) {
            let pixel = mirror_texel(uv, record.extent.xy);
            let z = mirror_load_depth(mirror_depth, pixel, slot);
            if z == 0.0 { break; }
            let center = (vec2<f32>(pixel) + 0.5) / record.extent.xy;
            let clip = vec4(center * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
            let scenery = record.inverse_view_proj * clip;
            along = max(dot(scenery.xyz / scenery.w - world, ray), 0.0);
            uv = mirror_uv(record, world + ray * along);
            if !mirror_inside(uv) { return vec4(0.0); }
        }
    }

    if band {
        let hit = mirror_hit(record, mirror_depth, slot, mirror_texel(uv, record.extent.xy));
        if hit.w != 0.0 && hit.y < surface.y - 0.001 { return vec4(0.0); }
    }

    let pixel = uv * record.extent.xy;
    if slope <= 0.00001 {
        if band {
            let center = clamp(pixel, vec2(0.5), record.extent.xy - 0.5);
            // A band is drawn at half scale. A fraction of its next level
            // keeps silhouettes from hopping a full source texel under TAAU.
            let sharp = textureSampleLevel(mirror_colour, mirror_sampler, center / record.extent.zw, slot, minimum_band_lod);
            return vec4(sharp.rgb / environment_storage_scale(), sharp.a);
        }
        let sharp = mirror_sharp(record, mirror_colour, mirror_depth, mirror_sampler, slot, flat, pixel, depth);
        return vec4(sharp.rgb / environment_storage_scale(), sharp.a);
    }
    // Project the reflected ray's local slope derivatives into the mirror.
    // The projected covariance supplies a minor-axis mip and a major-axis
    // spread. It naturally grows with the length of the reflected path.
    let tangent_x = vec3(-n.y, n.x, 0.0) * n.y;
    let tangent_z = vec3(0.0, n.z, -n.y) * n.y;
    let ray_x = -2.0 * (dot(incident, tangent_x) * n + dot(incident, n) * tangent_x);
    let ray_z = -2.0 * (dot(incident, tangent_z) * n + dot(incident, n) * tangent_z);
    let point = world + ray * along;
    let clip = record.view_proj * vec4(point, 1.0);
    let clip_x = record.view_proj * vec4(ray_x * along, 0.0);
    let clip_z = record.view_proj * vec4(ray_z * along, 0.0);
    let scale = record.extent.xy * vec2(0.5, -0.5) / max(clip.w, 0.05);
    let ndc = clip.xy / max(clip.w, 0.05);
    let jx = (clip_x.xy - ndc * clip_x.w) * scale;
    let jz = (clip_z.xy - ndc * clip_z.w) * scale;
    let x = vec2(jx.x, jz.x);
    let y = vec2(jx.y, jz.y);
    let ell = mat2x2(vec2(covariance.x, covariance.y), vec2(covariance.y, covariance.z));
    let xx = dot(x, ell * x);
    let xy = dot(x, ell * y);
    let yy = dot(y, ell * y);
    let spread = length(vec2(xx - yy, 2.0 * xy));
    let major = max(0.0, 0.5 * (xx + yy + spread));
    let minor = max(0.0, 0.5 * (xx + yy - spread));
    let axis = select(vec2(0.0, 1.0), vec2(1.0, 0.0), xx >= yy);
    var direction = axis;
    if abs(xy) > 0.0001 {
        direction = normalize(vec2(xy, major - xx));
    }
    // Bound the core of the footprint by its angular width. At glancing
    // incidence one large isotropic mip would average the strip of lit land
    // into the uncovered sky. Send the remaining spread along the major axis.
    let core_limit = max(2.0, 0.012 * record.extent.y);
    let footprint = clamp(sqrt(minor), 1.0, core_limit);
    let offset = direction * min(sqrt(major), 2.75 * footprint);
    let lod = max(log2(footprint), select(0.0, minimum_band_lod, band));
    let border = min(pixel, record.extent.xy - pixel);
    let fade = smoothstep(0.0, footprint + length(offset), min(border.x, border.y))
        * (1.0 - smoothstep(0.15, 0.44, slope));
    let center = clamp(pixel, vec2(0.5), record.extent.xy - 0.5);
    let size = record.extent.zw;
    let filtered = (
        textureSampleLevel(mirror_colour, mirror_sampler, (center - offset) / size, slot, lod)
        + 2.0 * textureSampleLevel(mirror_colour, mirror_sampler, center / size, slot, lod)
        + textureSampleLevel(mirror_colour, mirror_sampler, (center + offset) / size, slot, lod)
    ) * 0.25;
    // The few taps along the major axis underestimate the covered weight
    // of a narrow, glancing lobe. Keep the colour and coverage paired while
    // restoring part of that weight. A zero-coverage sample still gives sky.
    let grazing = broad * (1.0 - smoothstep(0.06, 0.42, ray.y));
    let coverage = mix(filtered.a, sqrt(max(0.0, filtered.a)), grazing);
    let supported = filtered * (fade * coverage / max(filtered.a, 0.00001));
    return vec4(supported.rgb / environment_storage_scale(), supported.a);
}
