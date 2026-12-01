@group(3) @binding(42) var mirror_colour: texture_2d_array<f32>;
@group(3) @binding(43) var mirror_depth: texture_2d_array<f32>;
@group(3) @binding(44) var mirror_sampler: sampler;
@group(3) @binding(45) var<storage, read> mirrors: WaterMirrors;

fn mirror_slot(level: f32) -> i32 {
    let a = abs(level - mirrors.levels.x);
    let b = abs(level - mirrors.levels.y);
    if mirrors.levels.z > 0.0 && a <= 1.0 && (a <= b || mirrors.levels.w == 0.0) { return 0; }
    if mirrors.levels.w > 0.0 && b <= 1.0 { return 1; }
    return -1;
}

fn mirror_inside(uv: vec2<f32>) -> bool {
    return all(uv >= vec2(0.0)) && all(uv < vec2(1.0));
}

fn mirror_sharp(record: SecondaryViewRecord, slot: i32, flat: vec3<f32>, pixel: vec2<f32>) -> vec4<f32> {
    let edge = record.extent.xy - 0.5;
    let size = record.extent.zw;
    let center = clamp(pixel, vec2(0.5), edge);
    let sharp = textureSampleLevel(mirror_colour, mirror_sampler, center / size, slot, 0.0);
    if sharp.a >= 1.0 {
        return sharp;
    }

    // The projected foot of a clipped bank can fall between raster samples.
    // Complete just that foot from the next sample above the plane. A distant
    // silhouette has depth too, but its height above the plane excludes it.
    let up = mirror_uv(record, flat + vec3(0.0, 0.25, 0.0)) * record.extent.xy - pixel;
    let shore_pixel = clamp(center + 1.25 * up / max(length(up), 0.0001), vec2(0.5), edge);
    let neighbour = vec2<i32>(shore_pixel);
    let depth = textureLoad(mirror_depth, neighbour, slot, 0).x;
    if depth > 0.0 {
        let ndc = ((vec2<f32>(neighbour) + 0.5) / record.extent.xy) * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
        let hit = record.inverse_view_proj * vec4(ndc, depth, 1.0);
        let point = hit.xyz / hit.w;
        let height = point.y - flat.y;
        let foot = min(0.5, 3.0 * distance(point, record.camera.xyz) / record.extent.y);
        let coverage = 1.0 - smoothstep(0.6 * foot, foot, height);
        let covered = textureLoad(mirror_colour, neighbour, slot, 0);
        return sharp + covered * (coverage * (1.0 - sharp.a));
    }
    return sharp;
}

fn mirror_light(
    slot: i32, surface: vec3<f32>, surface_normal: vec3<f32>, covariance: vec3<f32>,
) -> vec4<f32> {
    let record = mirrors.records[u32(slot)];
    let level = mirrors.levels[u32(slot)];
    let flat = vec3(surface.x, level, surface.z);
    let slope = sqrt(max(0.0, covariance.x + covariance.z));
    // Once the footprint spans many wave normals, centre its broad lobe
    // close to the level reflection. Keep the resolved ray in the breeze.
    let broad = smoothstep(0.045, 0.18, slope);
    let n = normalize(mix(surface_normal, vec3(0.0, 1.0, 0.0), 0.92 * broad));
    let world = mix(surface, flat, 0.86 * broad);
    let incident = normalize(world - view.camera_xyz_time.xyz);
    let ray = reflect(incident, n);
    if ray.y <= 0.0 { return vec4(0.0); }
    var uv = mirror_uv(record, flat);
    if !mirror_inside(uv) { return vec4(0.0); }
    var along = length(world - view.camera_xyz_time.xyz);
    if abs(world.y - level) > 0.0001 || dot(n.xz, n.xz) > 0.00000001 {
        for (var i = 0u; i < 2u; i++) {
            let pixel = mirror_texel(uv, record.extent.xy);
            let z = textureLoad(mirror_depth, pixel, slot, 0).x;
            if z == 0.0 { break; }
            let center = (vec2<f32>(pixel) + 0.5) / record.extent.xy;
            let clip = vec4(center * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
            let scenery = record.inverse_view_proj * clip;
            along = max(dot(scenery.xyz / scenery.w - world, ray), 0.0);
            uv = mirror_uv(record, world + ray * along);
            if !mirror_inside(uv) { return vec4(0.0); }
        }
    }

    let pixel = uv * record.extent.xy;
    if slope <= 0.00001 {
        let sharp = mirror_sharp(record, slot, flat, pixel);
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
    let lod = log2(footprint);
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
