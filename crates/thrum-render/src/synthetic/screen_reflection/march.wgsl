// LIGHTING WP4: screen-space reflections marched inside the light step's glossy
// term against the view's kept copy of the last submitted frame.
struct ScreenReflectionFrame {
    previous_view_proj: mat4x4<f32>,
    previous_inv_view_proj: mat4x4<f32>,
    previous_camera: vec4<f32>,
    extent_phase_valid: vec4<u32>,
    params: vec4<f32>,
}

@group(1) @binding(40) var<uniform> reflection_frame: ScreenReflectionFrame;
@group(1) @binding(41) var reflection_image: texture_2d<f32>;
@group(1) @binding(42) var<uniform> reflection_exposure: vec4<f32>;

const REFLECTION_EDGE_MARGIN: f32 = 0.12;
const REFLECTION_BINARY_STEPS: u32 = 5u;

fn reflection_world_from_ndc(ndc: vec3<f32>) -> vec3<f32> {
    let h = reflection_frame.previous_inv_view_proj * vec4<f32>(ndc, 1.0);
    return h.xyz / h.w;
}

fn reflection_step_t(u: f32) -> f32 {
    return u * (0.35 + 0.65 * u);
}

fn screen_reflection_fade(
    hit_uv: vec2<f32>,
    roughness: f32,
    roughness_limit: f32,
    r_dot_v: f32,
    hit_t: f32,
) -> f32 {
    let edge_uv = min(hit_uv, vec2<f32>(1.0) - hit_uv);
    let min_edge = min(edge_uv.x, edge_uv.y);
    let edge_fade = smoothstep(0.0, REFLECTION_EDGE_MARGIN, min_edge);
    let roughness_fade = 1.0 - smoothstep(roughness_limit * 0.5, roughness_limit, roughness);
    let facing_fade = 1.0 - smoothstep(0.55, 0.92, r_dot_v);
    let distance_fade = 1.0 - smoothstep(0.85, 1.0, hit_t);
    return edge_fade * roughness_fade * facing_fade * distance_fade;
}

fn reflection_sample_colour(
    hit_uv: vec2<f32>,
    hit_depth: f32,
    roughness: f32,
    roughness_limit: f32,
    extent: vec2<i32>,
    pixel_position: vec2<f32>,
) -> vec3<f32> {
    let extent_f = vec2<f32>(extent);
    let centre_px = hit_uv * extent_f;
    let centre_i = clamp(vec2<i32>(centre_px), vec2<i32>(0), extent - vec2<i32>(1));
    let centre_colour = max(textureLoad(reflection_image, centre_i, 0).rgb, vec3<f32>(0.0));
    let blur_radius = smoothstep(0.06, roughness_limit, roughness) * 4.5;
    if blur_radius <= 0.25 {
        return centre_colour;
    }
    let angle = 6.2831853 * fract(52.9829189 * fract(dot(pixel_position, vec2<f32>(0.06711056, 0.00583715))));
    let c = cos(angle);
    let s = sin(angle);
    let depth_tol = max(hit_depth * 0.06, 1e-4);
    var sum = centre_colour;
    var weight_sum = 1.0;
    let offsets = array<vec2<f32>, 4>(
        vec2<f32>(c, s),
        vec2<f32>(-s, c),
        vec2<f32>(-c, -s),
        vec2<f32>(s, -c),
    );
    for (var i = 0u; i < 4u; i = i + 1u) {
        let tap_i = clamp(vec2<i32>(centre_px + offsets[i] * blur_radius), vec2<i32>(0), extent - vec2<i32>(1));
        let tap = textureLoad(reflection_image, tap_i, 0);
        if tap.a > 0.0 && abs(tap.a - hit_depth) <= depth_tol {
            sum += max(tap.rgb, vec3<f32>(0.0));
            weight_sum += 1.0;
        }
    }
    return sum / weight_sum;
}

fn screen_reflection(
    world_position: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    ray: vec3<f32>,
    roughness: f32,
    pixel_position: vec4<f32>,
) -> vec4<f32> {
    let roughness_limit = reflection_frame.params.x;
    if reflection_frame.extent_phase_valid.w == 0u || roughness >= roughness_limit {
        return vec4<f32>(0.0);
    }
    let extent_u = reflection_frame.extent_phase_valid.xy;
    if extent_u.x == 0u || extent_u.y == 0u {
        return vec4<f32>(0.0);
    }
    let max_steps = max(u32(reflection_frame.params.y), 1u);
    let thickness = reflection_frame.params.z;
    let max_distance = reflection_frame.params.w;

    // Small normal bias avoids self-intersection with the surface the ray leaves.
    let p0 = world_position + n * 0.03;
    let p1 = p0 + ray * max_distance;
    let clip0 = reflection_frame.previous_view_proj * vec4<f32>(p0, 1.0);
    if clip0.w <= 1e-4 {
        return vec4<f32>(0.0);
    }
    var clip1 = reflection_frame.previous_view_proj * vec4<f32>(p1, 1.0);
    if clip1.w < 0.05 {
        let denom = clip0.w - clip1.w;
        if abs(denom) < 1e-6 {
            return vec4<f32>(0.0);
        }
        let tc = clamp((clip0.w - 0.05) / denom, 0.0, 1.0);
        clip1 = mix(clip0, clip1, tc);
    }
    let ndc0 = clip0.xyz / clip0.w;
    let ndc1 = clip1.xyz / clip1.w;
    let uv0 = vec2<f32>(ndc0.x * 0.5 + 0.5, 0.5 - ndc0.y * 0.5);
    let uv1 = vec2<f32>(ndc1.x * 0.5 + 0.5, 0.5 - ndc1.y * 0.5);
    let z0 = ndc0.z;
    let z1 = ndc1.z;

    let extent_i = vec2<i32>(extent_u);
    let extent_f = vec2<f32>(extent_u);
    if length((uv1 - uv0) * extent_f) < 1.0 {
        return vec4<f32>(0.0);
    }

    var jitter = 0.5;
    if roughness > 0.06 {
        let ign = fract(52.9829189 * fract(dot(pixel_position.xy, vec2<f32>(0.06711056, 0.00583715))));
        jitter = mix(0.5, ign, smoothstep(0.06, 0.25, roughness));
    }

    var t_prev = 0.0;
    var hit_found = false;
    var hit_uv = vec2<f32>(0.0);
    var hit_depth = 0.0;
    var hit_t = 0.0;
    let inv_steps = 1.0 / f32(max_steps);

    for (var i = 0u; i < max_steps; i = i + 1u) {
        let u = (f32(i) + jitter) * inv_steps;
        let t_curr = reflection_step_t(u);
        let uv = mix(uv0, uv1, t_curr);
        if uv.x < 0.0 || uv.x >= 1.0 || uv.y < 0.0 || uv.y >= 1.0 {
            break;
        }
        let ray_z = mix(z0, z1, t_curr);
        let coord = clamp(vec2<i32>(uv * extent_f), vec2<i32>(0), extent_i - vec2<i32>(1));
        let scene_z = textureLoad(reflection_image, coord, 0).a;
        if scene_z > 0.0 && ray_z <= scene_z {
            // Refine the crossing with binary search before testing world thickness,
            // so real walls pass cleanly while rays passing behind thin posts reject.
            var lo = t_prev;
            var hi = t_curr;
            for (var b = 0u; b < REFLECTION_BINARY_STEPS; b = b + 1u) {
                let mid = 0.5 * (lo + hi);
                let mid_uv = mix(uv0, uv1, mid);
                let mid_z = mix(z0, z1, mid);
                let mid_coord = clamp(vec2<i32>(mid_uv * extent_f), vec2<i32>(0), extent_i - vec2<i32>(1));
                let mid_scene_z = textureLoad(reflection_image, mid_coord, 0).a;
                if mid_scene_z > 0.0 && mid_z <= mid_scene_z {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let r_uv = mix(uv0, uv1, hi);
            let r_z = mix(z0, z1, hi);
            let r_coord = clamp(vec2<i32>(r_uv * extent_f), vec2<i32>(0), extent_i - vec2<i32>(1));
            let r_scene_z = textureLoad(reflection_image, r_coord, 0).a;
            if r_scene_z > 0.0 {
                let r_ndc_xy = vec2<f32>(r_uv.x * 2.0 - 1.0, 1.0 - r_uv.y * 2.0);
                let ray_world = reflection_world_from_ndc(vec3<f32>(r_ndc_xy, r_z));
                let hit_world = reflection_world_from_ndc(vec3<f32>(r_ndc_xy, r_scene_z));
                let sep = distance(ray_world, hit_world);
                let along = dot(hit_world - p0, ray);
                if along > 0.0 && sep <= thickness {
                    hit_found = true;
                    hit_uv = r_uv;
                    hit_depth = r_scene_z;
                    hit_t = hi;
                    break;
                }
            }
        }
        t_prev = t_curr;
    }

    if !hit_found {
        return vec4<f32>(0.0);
    }

    let fade = screen_reflection_fade(hit_uv, roughness, roughness_limit, dot(ray, v), hit_t);
    if fade <= 1e-4 {
        return vec4<f32>(0.0);
    }
    let stored = reflection_sample_colour(
        hit_uv,
        hit_depth,
        roughness,
        roughness_limit,
        extent_i,
        pixel_position.xy,
    );
    let scale = max(reflection_exposure.x, 1e-30);
    return vec4<f32>(stored / scale, fade);
}
