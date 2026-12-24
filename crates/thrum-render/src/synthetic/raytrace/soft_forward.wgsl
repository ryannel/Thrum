@group(1) @binding(19) var<uniform> soft_frame: SoftSunFrame;
@group(1) @binding(20) var soft_values: texture_2d<f32>;
@group(1) @binding(21) var soft_samples: texture_2d<u32>;

// The engine's motion classes: mask bit 3 + k marks an entity whose
// translation changed by at least 1 cm * 2^k this tick or since the previous
// recorded frame, whichever is further, so a frame spanning ticks keeps its reach.
const RAY_MASK_MOTION: u32 = 8u;
const MOTION_CLASSES: u32 = 5u;
const MOTION_CLASS_METRES: f32 = 0.01;

fn meets_mover(origin: vec3<f32>, direction: vec3<f32>, mask: u32, reach: f32) -> bool {
    var query: ray_query;
    rayQueryInitialize(&query, scene_structure, RayDesc(RAY_FLAG_FORCE_OPAQUE |
        RAY_FLAG_TERMINATE_ON_FIRST_HIT, mask, 0.0, reach, origin, direction));
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query).kind != RAY_QUERY_INTERSECTION_NONE;
}

// The distance to the nearest entity that moved at all, within reach. Every
// moving entity carries the lowest class bit, because the classes nest.
fn nearest_mover(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> f32 {
    var query: ray_query;
    rayQueryInitialize(&query, scene_structure, RayDesc(RAY_FLAG_FORCE_OPAQUE,
        RAY_MASK_MOTION, 0.0, reach, origin, direction));
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    return select(reach * 2.0, hit.t, hit.kind != RAY_QUERY_INTERSECTION_NONE);
}

// Whether the Sun's centre or a rim ray meets an entity whose shadow here moved
// further since the history's frame than the soft edge is wide. The edge at
// distance t is the disc's width there, t * 2 tan(radius), so a caster that
// moved d casts an outrunning shadow on this fragment when it lies nearer than
// d / (2 tan r). A class marks a step of one to two of its lengths; each is
// judged at the longer, so quantisation never hides a shadow that outran its
// edge. One query finds the nearest mover; only classes whose reach covers it
// are asked, the furthest-reaching first.
fn shadow_outruns_edge(origin: vec3<f32>, direction: vec3<f32>) -> bool {
    let tangent = normalize(cross(direction, select(vec3(0.0, 1.0, 0.0),
        vec3(1.0, 0.0, 0.0), abs(direction.y) > 0.9)));
    let bitangent = cross(direction, tangent);
    let rim = array(direction, direction + tangent * tan(soft_frame.radius),
        direction - tangent * tan(soft_frame.radius), direction + bitangent * tan(soft_frame.radius),
        direction - bitangent * tan(soft_frame.radius));
    let unit_reach = MOTION_CLASS_METRES / (2.0 * tan(soft_frame.radius));
    let furthest = unit_reach * f32(2u << (MOTION_CLASSES - 1u));
    for (var sample = 0u; sample <= soft_frame.rim_rays; sample++) {
        let ray = normalize(rim[sample]);
        let nearest = nearest_mover(origin, ray, furthest);
        for (var motion = MOTION_CLASSES; motion > 0u; motion--) {
            let reach = unit_reach * f32(1u << motion);
            if reach < nearest { break; }
            if meets_mover(origin, ray, RAY_MASK_MOTION << (motion - 1u), reach) {
                return true;
            }
        }
    }
    return false;
}

// Counts the rim rays that reach the Sun on today's geometry.
fn sun_rim_lit(origin: vec3<f32>, inside: vec3<f32>, normal: vec3<f32>,
    outward: vec3<f32>, direction: vec3<f32>, granted: bool) -> u32 {
    let tangent = normalize(cross(direction, select(vec3(0.0, 1.0, 0.0),
        vec3(1.0, 0.0, 0.0), abs(direction.y) > 0.9)));
    let bitangent = cross(direction, tangent);
    let rim = array(tangent, -tangent, bitangent, -bitangent);
    let radius = tan(soft_frame.radius);
    var lit = 0u;
    for (var sample = 0u; sample < soft_frame.rim_rays; sample++) {
        let ray = normalize(direction + rim[sample] * radius);
        var blocked: bool;
        if dot(outward, ray) >= 0.0 {
            blocked = shadow_ray_blocked(origin, ray, 1e30);
        } else if granted {
            let crossing = closest_shadow_hit(inside, ray, 1e30);
            if crossing.kind == RAY_QUERY_INTERSECTION_NONE {
                blocked = false;
            } else if shadow_same_receiver(origin, inside, normal, crossing) {
                blocked = shadow_ray_blocked_from(inside, ray, shadow_after(crossing), 1e30);
            } else {
                blocked = true;
            }
        } else {
            blocked = shadow_ray_blocked(inside, ray, 1e30);
        }
        lit += select(1u, 0u, blocked);
    }
    return lit;
}

// It reads how the normal turns from pixel to pixel, and returns by itself where the surface faces away.
const SUN_SEARCH_HAS_SLOPES: bool = true;
fn sun_visibility(input: VertexOutput, receiver: ShadowReceiver) -> f32 {
    if soft_frame.enabled == 0u { return hard_sun_visibility(input, receiver); }
    let direction = light.direction_to_light.xyz;
    let cosine = dot(receiver.normal, direction);
    // Bound the local body passage by the scale implied by the change in
    // shading normal. This keeps a nearly tangent ray from excusing a remote
    // sheet joined to the receiving mesh while preserving the gap test.
    let normal_change = max(length(dpdx(receiver.normal)), length(dpdy(receiver.normal)));
    let footprint = max(length(receiver.dx), length(receiver.dy));
    let passage_limit = 4.0 * footprint / max(normal_change, 1e-8);
    if cosine <= 0.0 { return 1.0; }

    let plane = cross(receiver.dx, receiver.dy);
    let outward = select(-plane, plane, dot(plane, receiver.normal) >= 0.0);
    let plane_cosine = dot(outward, direction) / max(length(plane), 1e-12);
    let band = plane_cosine <= sin(soft_frame.radius);
    let origin = shadow_ray_origin(receiver.position, receiver.normal);
    let inside = shadow_ray_origin(receiver.position, -receiver.normal);
    var centre = 1.0;
    var granted = false;
    if band {
        let surface = input.shadow_surface;
        let gap = (surface.w - dot(surface.xyz, input.normal)) / max(length(input.normal), 1e-6);
        let crossing = closest_shadow_hit(inside, direction, 1e30);
        if crossing.kind != RAY_QUERY_INTERSECTION_NONE {
            let lift = dot(receiver.position - inside, receiver.normal);
            // A vanishing shading cosine cannot make the reach unbounded while
            // the ray still descends through this face's plane.
            let reach_cosine = max(cosine, -plane_cosine);
            if gap > 0.0 && crossing.t <= passage_limit && crossing.t * reach_cosine <= 21.0 * gap + lift {
                granted = shadow_same_receiver(origin, inside, receiver.normal, crossing);
            }
            centre = select(0.0, 1.0, granted &&
                !shadow_ray_blocked_from(inside, direction, shadow_after(crossing), 1e30));
        }
    } else {
        centre = select(1.0, 0.0, shadow_ray_blocked(origin, direction, 1e30));
    }

    let previous = input.current_clip + input.clip_delta;
    if soft_frame.valid == 0u || input.history_valid == 0u || previous.w <= 0.0 {
        return centre;
    }
    let pixel = soft_previous_pixel(input.position.xy, motion_vector(input), soft_frame.jitter_delta);
    if !soft_within(pixel, soft_frame.extent) { return centre; }
    let samples = textureLoad(soft_samples, pixel, 0);
    if !soft_depth_matches(bitcast<f32>(samples.z), previous.z / previous.w) {
        return centre;
    }
    let values = textureLoad(soft_values, pixel, 0);
    let channel = select(0u, 1u, band && !granted);
    let soft = values[channel];
    let settled = values[channel + 2u] > 0.0;
    if settled { return centre; }
    // The stored value may round to an endpoint even though a ray disagreed.
    // Retain that cue. Recheck fractional edges against the disc right now
    // so an edge that moved away cannot stay attached to the old silhouette.
    if soft_frame.rim_rays > 0u && soft > 0.0 && soft < 1.0 {
        let rays = soft_frame.rim_rays;
        let lit = sun_rim_lit(origin, inside, receiver.normal, outward, direction, granted);
        let agree = select(0u, rays, centre == 1.0);
        // Shadow motion alone clears the old edge immediately. If the Sun
        // moved, check the oldest retained disc on today's geometry: a
        // disagreement there can still be leaving the temporal window.
        if lit == agree && (soft_frame.oldest_sun.w < 0.0625 || sun_rim_lit(origin, inside,
            receiver.normal, outward, soft_frame.oldest_sun.xyz, granted) == agree) {
            return centre;
        }
        // The history may still describe where a moving caster was. Where
        // today's centre and rim rays, or the oldest retained disc's, meet an
        // entity whose shadow here moved further this tick than the soft edge
        // is wide, and today's share of the Sun differs from the history by
        // more than one and a quarter of its steps (a quarter of the disc at
        // four rim rays), the share is the current shadow. A slow or high
        // caster's wide penumbra, still geometry under a moving Sun, and the
        // terminator band keep their smooth history.
        let step = 1.0 / f32(rays + 1u);
        let fresh = (centre + f32(lit)) * step;
        if !band && abs(soft - fresh) > 1.25 * step && (shadow_outruns_edge(origin, direction) ||
            (soft_frame.oldest_sun.w >= 0.0625 && shadow_outruns_edge(origin, soft_frame.oldest_sun.xyz))) {
            return fresh;
        }
    }
    return soft;
}
