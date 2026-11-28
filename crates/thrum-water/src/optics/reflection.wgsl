// Locate the first mapped bank crossing, including a crossing hidden from
// the camera. The depth march alone can step over it at a grazing angle.
fn bank_crossing(origin: vec3<f32>, ray: vec3<f32>, reach: f32) -> f32 {
    var previous = 0.06;
    for (var i = 1u; i <= 24u; i++) {
        let phase = f32(i) / 24.0;
        let t = mix(0.06, reach, phase * phase);
        let p = origin + ray * t;
        if p.y > reflection_bed(p.xz) { previous = t; continue; }

        var lo = previous;
        var hi = t;
        for (var j = 0u; j < 7u; j++) {
            let mid = (lo + hi) * 0.5;
            let q = origin + ray * mid;
            if q.y > reflection_bed(q.xz) { lo = mid; } else { hi = mid; }
        }
        return hi;
    }
    return reach;
}

fn above_bank(point: vec3<f32>) -> f32 {
    return point.y - reflection_bed(point.xz);
}

fn scene_edge(uv: vec2<f32>) -> f32 {
    let margin = min(uv, 1.0 - uv);
    return smoothstep(0.015, 0.14, min(margin.x, margin.y));
}

fn reach_weight(along: f32, reach: f32) -> f32 {
    return 1.0 - smoothstep(0.75 * reach, reach, along);
}

struct ReflectionLayer {
    hit: GatherHit,
    along: f32,
    weight: f32,
}

fn no_reflection(reach: f32) -> ReflectionLayer {
    return ReflectionLayer(empty_hit(), reach, 0.0);
}

fn reflect_layer(layer: ReflectionLayer, background: vec3<f32>, fresnel: f32) -> vec3<f32> {
    if layer.weight <= 0.0 { return background; }
    return mix(background, fresnel * hit_light(layer.hit), layer.weight);
}

fn mapped_agreement(hit: GatherHit, point: vec3<f32>) -> f32 {
    if hit.distance <= 0.0 || registered_source(hit) { return 0.0; }
    let height = abs(above_bank(hit.point));
    let offset = length(hit.point.xz - point.xz);
    return (1.0 - smoothstep(0.21, 0.32, height)) * (1.0 - smoothstep(1.4, 2.0, offset));
}

// Only a nearer opaque hit above the mapped bed can hide this crossing.
fn hides_bank(hit: GatherHit, point: vec3<f32>) -> bool {
    return hit.distance > 0.0
        && hit.distance < length(point - view.camera_xyz_time.xyz) - 0.15
        && above_bank(hit.point) > 0.32;
}

// The hidden texel supplies no ground colour. Walk out from it in source
// space and carry one verified ground sample back to the crossing. The
// distance falloff reaches zero before the bounded search runs out.
fn nearby_bank(point: vec3<f32>, uv: vec2<f32>) -> GatherHit {
    let directions = array(vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0));
    let stride = 1.0 / 720.0;
    var best = empty_hit();
    for (var ring = 1u; ring <= 16u; ring++) {
        let offset = f32(ring) * stride;
        for (var i = 0u; i < 4u; i++) {
            let location = uv + offset * directions[i];
            var sample = gather_at(location);
            if sample.distance <= 0.0 || registered_source(sample) { continue; }
            let height = 1.0 - smoothstep(0.21, 0.32, abs(above_bank(sample.point)));
            let displacement = length(sample.point.xz - point.xz);
            let locality = 1.0 - smoothstep(4.0, 8.0, displacement);
            sample.edge = height * locality * (1.0 - smoothstep(0.013, 0.022, offset));
            if sample.edge >= 1.0 { return sample; }
            if sample.edge > best.edge { best = sample; }
        }
    }
    return best;
}

fn foreground_agreement(hit: GatherHit) -> f32 {
    if hit.distance == 0.0 { return 0.0; }
    return hit.edge * smoothstep(0.22, 0.4, above_bank(hit.point));
}

// A steep reflected ray can skip a narrow run of the copied foreground
// depth and reach mapped ground instead. Resolve a single source from the
// adjacent projected rays while the bank is known to be occluded. Each
// candidate still has to agree with the original world-space ray.
fn trace_scene(
    origin: vec3<f32>, ray: vec3<f32>, limit: f32, crossing: f32, hidden: bool,
) -> GatherHit {
    let scenery = OpticsBody(vec4(0.0), vec4(0.0));
    var hit = trace(origin, ray, vec2(0.06, limit), scenery, false, vec2(0.0), 0.0);
    if !hidden { return hit; }
    var support = foreground_agreement(hit);
    if support >= 1.0 { return hit; }

    let range = min(crossing + 0.3, limit);
    let radius = 1.7 * view_aux.viewport_inv_viewport.zw;
    let directions = array(vec2(0.0, 1.0), vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(-1.0, 0.0));
    for (var i = 0u; i < 4u; i++) {
        let candidate = trace(origin, ray, vec2(0.06, range), scenery, false, directions[i] * radius, 0.0);
        let next = foreground_agreement(candidate);
        if next > support {
            support = next;
            hit = candidate;
            if support >= 1.0 { break; }
        }
    }
    return hit;
}

fn scene_reflection(
    origin: vec3<f32>, ray: vec3<f32>, reach: f32, still: f32, body_layer: ReflectionLayer,
) -> ReflectionLayer {
    let limit = select(reach, body_layer.along, body_layer.weight >= 1.0);
    if limit <= 0.06 { return no_reflection(reach); }
    let crossing = bank_crossing(origin, ray, limit);
    let mapped = crossing < limit;
    let point = origin + ray * crossing;
    let projected = optics_project(point);
    let bank_border = scene_edge(projected.xy);
    var bank = empty_hit();
    var agreement = 0.0;
    var hidden = false;
    if mapped && projected.z >= 0.0 && bank_border > 0.0 {
        bank = gather_at(projected.xy);
        agreement = mapped_agreement(bank, point);
        hidden = agreement == 0.0 && hides_bank(bank, point);
        if hidden {
            bank = nearby_bank(point, projected.xy);
            agreement = bank.edge;
        }
    }

    var hit = trace_scene(origin, ray, limit, crossing, hidden);
    var along = select(crossing, dot(hit.point - origin, ray), hit.distance > 0.0);
    var border = scene_edge(optics_uv(hit.pixel));
    var strength = hit.edge;
    if hit.distance > 0.0 && mapped {
        let height = above_bank(hit.point);
        let ground = (1.0 - smoothstep(0.20, 0.36, abs(height)))
            * (1.0 - smoothstep(1.0, 2.5, abs(along - crossing)));
        // Depth agreement changes coverage continuously at a silhouette.
        let foreground = smoothstep(0.22, 0.45, height);
        strength = mix(strength, smoothstep(0.0, 0.075, strength), foreground);
        let before = 1.0 - smoothstep(0.25, 0.8, along - crossing);
        if hidden { strength *= max(before, ground); }
        // A depth-verified bank behind the silhouette supports scene
        // coverage. At a hidden crossing the nearby ground estimate
        // supplies that support only within its own distance falloff.
        let coverage = agreement * foreground * before * bank_border
            * reach_weight(crossing, reach);
        strength = mix(strength, 1.0, coverage);
        if !hidden && agreement > 0.0 && ground > 0.0 {
            // Close estimates of the same ground refine one lookup.
            let contribution = agreement * ground * (1.0 - strength);
            let uv = mix(optics_uv(hit.pixel), projected.xy, contribution);
            let resolved = gather_at(uv);
            strength = max(strength, agreement * ground);
            if resolved.distance <= 0.0 || any(resolved.pixel != hit.pixel) {
                strength *= mapped_agreement(resolved, point);
            }
            hit = resolved;
            along = mix(along, crossing, contribution);
            border = scene_edge(uv);
        }
    }
    if strength <= 0.0 && agreement > 0.0 {
        hit = bank;
        along = crossing;
        strength = agreement;
        border = bank_border;
    }

    let weight = select(0.0, still * reach_weight(along, reach) * border * strength,
        hit.distance > 0.0);
    return ReflectionLayer(hit, along, weight);
}
