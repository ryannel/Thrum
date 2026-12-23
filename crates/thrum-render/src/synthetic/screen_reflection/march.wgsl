// LIGHTING WP4: screen-space reflections marched inside the light step's glossy
// term against the view's kept copy of the last submitted frame.
//
// The ray is clipped to the image, then walked tile by tile through the kept
// frame's 8 x 8 nearest and farthest depths, and pixel by pixel only inside a tile
// whose depths it could meet, so no reflected surface falls between two steps.
struct ScreenReflectionFrame {
    // World to the kept frame's raster clip space, and back.
    kept_view_proj: mat4x4<f32>,
    kept_inv_view_proj: mat4x4<f32>,
    // This frame's raster clip space to the frame before it; the copy pass reads it.
    current_to_previous: mat4x4<f32>,
    // Kept extent, sampling phase, whether a kept frame may be read.
    extent_phase_valid: vec4<u32>,
    // This frame's drawn extent, the row where the tiles start.
    drawn_tile_row: vec4<u32>,
    // Roughness limit, load budget, thickness and reach in metres.
    params: vec4<f32>,
    // Size of a pixel one metre away, in metres.
    pixel: vec4<f32>,
}

@group(1) @binding(40) var<uniform> reflection_frame: ScreenReflectionFrame;
// Rows below `drawn_tile_row.z`: colour, reverse-Z depth in alpha, and in blue's low
// eight bits how far the surface moved. From that row on: each tile's nearest and
// farthest depth.
@group(1) @binding(41) var reflection_image: texture_2d<f32>;
@group(1) @binding(42) var<uniform> reflection_exposure: vec4<f32>;

// What the surface's own motion adds to its place in the kept frame, in clip
// space: zero where nothing but the camera moved. The light step sets it.
var<private> reflection_own_motion: vec4<f32> = vec4<f32>(0.0);

const REFLECTION_EDGE_MARGIN: f32 = 0.12;
const REFLECTION_MIN_LIFT: f32 = 0.03;
const REFLECTION_LIFT_PIXELS: f32 = 1.5;
const REFLECTION_TILE: f32 = 8.0;
const REFLECTION_MOVED_START: f32 = 0.01;
const REFLECTION_MOVED_END: f32 = 0.03;
const REFLECTION_MAX_BLUR: f32 = 0.012;
const REFLECTION_LOBE_TAPS: u32 = 25u;

fn reflection_kept_world(ndc: vec3<f32>) -> vec3<f32> {
    let h = reflection_frame.kept_inv_view_proj * vec4<f32>(ndc, 1.0);
    return h.xyz / h.w;
}

// Distance along the view axis; constant in an orthographic view.
fn reflection_view_depth(z: f32) -> f32 {
    return 1.0 / max(reflection_frame.kept_inv_view_proj[2].w * z
        + reflection_frame.kept_inv_view_proj[3].w, 1e-9);
}

fn screen_reflection_fade(
    hit_uv: vec2<f32>,
    roughness: f32,
    roughness_limit: f32,
    r_dot_v: f32,
    reach: f32,
) -> f32 {
    let edge_uv = min(hit_uv, vec2<f32>(1.0) - hit_uv);
    let min_edge = min(edge_uv.x, edge_uv.y);
    let edge_fade = smoothstep(0.0, REFLECTION_EDGE_MARGIN, min_edge);
    let roughness_fade = 1.0 - smoothstep(roughness_limit * 0.5, roughness_limit, roughness);
    let facing_fade = 1.0 - smoothstep(0.55, 0.92, r_dot_v);
    let distance_fade = 1.0 - smoothstep(0.7, 1.0, reach);
    return edge_fade * roughness_fade * facing_fade * distance_fade;
}

// Colour around the hit, and in alpha how much of a rough reflection's edge it covers.
// A smooth surface filters between pixels. A rougher one gathers its lobe, which
// widens with the ray's length, so a reflection is sharp where it joins its object.
fn reflection_sample_colour(
    hit_colour: vec3<f32>,
    hit_px: vec2<f32>,
    hit_view_depth: f32,
    blur_px: f32,
    entered_behind: bool,
    pixel_position: vec2<f32>,
) -> vec4<f32> {
    let last = vec2<i32>(reflection_frame.extent_phase_valid.xy) - vec2<i32>(1);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    var surface = 0.0;
    var sky = 0.0;
    let gather = blur_px > 0.75;
    let taps = select(4u, REFLECTION_LOBE_TAPS, gather);
    // A ray that slipped in behind an edge shows that object's own colour, as a filter
    // between two pixels does. Only a lobe that met a front reaches what lies beyond it.
    let one_surface = entered_behind || !gather;
    let beside = select(max(reflection_frame.params.z, 0.1 * hit_view_depth),
        0.05 + 0.01 * hit_view_depth, !gather);
    let corner = hit_px - 0.5;
    let base = floor(corner);
    let part = corner - base;
    let seed = pixel_position + 5.588238 * f32(reflection_frame.extent_phase_valid.z);
    let turn = 6.2831853 * fract(52.9829189 * fract(dot(seed, vec2<f32>(0.06711056, 0.00583715))));
    for (var i = 0u; i < taps; i = i + 1u) {
        var at = vec2<i32>(0);
        var weight = 1.0;
        if gather {
            let angle = turn + 2.3999632 * f32(i);
            let radius = blur_px * sqrt(f32(i) / f32(REFLECTION_LOBE_TAPS - 1u));
            at = vec2<i32>(floor(hit_px + radius * vec2<f32>(cos(angle), sin(angle))));
        } else {
            let offset = vec2<f32>(f32(i & 1u), f32(i >> 1u));
            at = vec2<i32>(base + offset);
            let share = mix(vec2<f32>(1.0) - part, part, offset);
            weight = share.x * share.y;
        }
        let tap = textureLoad(reflection_image, clamp(at, vec2<i32>(0), last), 0);
        let away = reflection_view_depth(tap.a) - hit_view_depth;
        if tap.a <= 0.0 {
            sky += select(weight, 0.0, one_surface);
        } else if away >= -beside && (away <= beside || !one_surface) {
            // Stored colour is already exposed: one glint must not outweigh its whole lobe.
            let colour = max(tap.rgb, vec3<f32>(0.0));
            let calm = weight / select(1.0, 1.0 + max(colour.r, max(colour.g, colour.b)), gather);
            sum += calm * colour;
            total += calm;
            surface += weight;
        }
    }
    if surface + sky <= 1e-4 {
        return vec4<f32>(max(hit_colour, vec3<f32>(0.0)), 1.0);
    }
    if surface <= 1e-4 {
        return vec4<f32>(0.0);
    }
    // Half a lobe on the sky is the silhouette itself, where a miss begins.
    let cover = clamp(2.0 * surface / (surface + sky) - 1.0, 0.0, 1.0);
    return vec4<f32>(sum / total, cover);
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
    // The middle of the image at no distance is the most any hit can keep.
    if screen_reflection_fade(vec2<f32>(0.5), roughness, roughness_limit, dot(ray, v), 0.0) <= 1e-4 {
        return vec4<f32>(0.0);
    }
    let budget = u32(reflection_frame.params.y);
    let thickness = reflection_frame.params.z;
    let reach = reflection_frame.params.w;
    let extent = vec2<f32>(reflection_frame.extent_phase_valid.xy);
    let last = vec2<i32>(reflection_frame.extent_phase_valid.xy) - vec2<i32>(1);
    let tile_row = i32(reflection_frame.drawn_tile_row.z);

    // Start where the surface was in the kept frame, so a moving one cannot meet
    // its own last image, and give way to the environment as it moves further.
    let still = reflection_frame.kept_view_proj * vec4<f32>(world_position, 1.0);
    let from_clip = still + reflection_own_motion;
    if from_clip.w <= 1e-4 || still.w <= 1e-4 {
        return vec4<f32>(0.0);
    }
    let shift = (from_clip.xy / from_clip.w - still.xy / still.w) * vec2<f32>(extent.x / extent.y, 1.0);
    let own = 0.5 * length(shift);
    let own_fade = 1.0 - smoothstep(REFLECTION_MOVED_START, REFLECTION_MOVED_END, own);
    if own_fade <= 0.0 {
        return vec4<f32>(0.0);
    }
    var origin = world_position;
    if own > 1e-5 {
        origin = reflection_kept_world(from_clip.xyz / from_clip.w);
    }

    // At a grazing angle the depth image is wrong by the ground a pixel covers. A
    // lift of that pixel's own size clears it at every distance.
    let lift = max(REFLECTION_MIN_LIFT, REFLECTION_LIFT_PIXELS * reflection_frame.pixel.x * from_clip.w);
    let p0 = origin + n * lift;
    let clip0 = reflection_frame.kept_view_proj * vec4<f32>(p0, 1.0);
    if clip0.w <= 1e-4 {
        return vec4<f32>(0.0);
    }
    var clip1 = reflection_frame.kept_view_proj * vec4<f32>(p0 + ray * reach, 1.0);
    if clip1.w < 0.05 {
        let denom = clip0.w - clip1.w;
        if abs(denom) < 1e-6 {
            return vec4<f32>(0.0);
        }
        clip1 = mix(clip0, clip1, clamp((clip0.w - 0.05) / denom, 0.0, 1.0));
    }
    let ndc0 = clip0.xyz / clip0.w;
    let ndc1 = clip1.xyz / clip1.w;
    let px0 = vec2<f32>(ndc0.x * 0.5 + 0.5, 0.5 - ndc0.y * 0.5) * extent;
    let px1 = vec2<f32>(ndc1.x * 0.5 + 0.5, 0.5 - ndc1.y * 0.5) * extent;
    let z0 = ndc0.z;
    let dz = ndc1.z - ndc0.z;
    var dpx = px1 - px0;
    // Keep both axes divisible.
    dpx = select(dpx, vec2<f32>(1e-4), abs(dpx) < vec2<f32>(1e-4));

    // Clip to the image: every load is spent where there is something to read.
    let ta = -px0 / dpx;
    let tb = (extent - px0) / dpx;
    let t_begin = max(max(min(ta.x, tb.x), min(ta.y, tb.y)), 0.0);
    let t_end = min(min(max(ta.x, tb.x), max(ta.y, tb.y)), 1.0);
    let dt = 1.0 / max(abs(dpx.x), abs(dpx.y));
    if t_end - t_begin < dt {
        return vec4<f32>(0.0);
    }

    var t = t_begin + 0.5 * dt;
    var t_before = t_begin;
    var z_before = z0 + dz * t_begin;
    var used = 0u;
    var found = false;
    var hit_px = vec2<f32>(0.0);
    var hit_texel = vec4<f32>(0.0);
    var hit_world = vec3<f32>(0.0);
    var entered_behind = false;
    while t < t_end && used < budget && !found {
        let tile = floor((px0 + dpx * t) / REFLECTION_TILE);
        let leave = ((tile + step(vec2<f32>(0.0), dpx)) * REFLECTION_TILE - px0) / dpx;
        let t_leave = min(max(min(leave.x, leave.y), t) + 0.02 * dt, t_end);
        let z_leave = z0 + dz * t_leave;
        let cell = textureLoad(reflection_image,
            clamp(vec2<i32>(tile), vec2<i32>(0), last / 8) + vec2<i32>(0, tile_row), 0).xy;
        used += 1u;
        let in_front = min(z_before, z_leave) > cell.x;
        let behind = reflection_view_depth(max(z_before, z_leave)) > reflection_view_depth(cell.y) + thickness;
        if cell.x <= 0.0 || in_front || behind {
            // The next pixel compares with the one before it, as inside a tile.
            t = t_leave;
            t_before = max(t_leave - dt, t_begin);
            z_before = z0 + dz * t_before;
            continue;
        }
        while t < t_leave && used < budget {
            let z = z0 + dz * t;
            let at = clamp(vec2<i32>(px0 + dpx * t), vec2<i32>(0), last);
            let texel = textureLoad(reflection_image, at, 0);
            used += 1u;
            if texel.a > 0.0 && z <= texel.a
                && reflection_view_depth(max(z_before, z)) <= reflection_view_depth(texel.a) + thickness {
                let centre = (vec2<f32>(at) + 0.5) / extent;
                let place = px0 + dpx * t;
                let world = reflection_kept_world(vec3<f32>(centre.x * 2.0 - 1.0, 1.0 - centre.y * 2.0, texel.a));
                let ray_world = reflection_kept_world(
                    vec3<f32>(place.x / extent.x * 2.0 - 1.0, 1.0 - place.y / extent.y * 2.0, z));
                // A ray that leaves a surface cannot meet what lies in that surface.
                if dot(world - origin, n) > 0.25 * dot(ray_world - origin, n) {
                    var t_hit = t;
                    // A sloping front may stand a step's depth ahead of the ray's last place.
                    let gap = reflection_view_depth(z_before) - reflection_view_depth(texel.a);
                    let stride = abs(reflection_view_depth(z) - reflection_view_depth(z_before));
                    entered_behind = gap > stride + 0.02;
                    if z_before > texel.a {
                        t_hit = mix(t_before, t, clamp((z_before - texel.a) / max(z_before - z, 1e-20), 0.0, 1.0));
                    }
                    hit_px = px0 + dpx * t_hit;
                    hit_texel = texel;
                    hit_world = world;
                    found = true;
                    break;
                }
            }
            t_before = t;
            z_before = z;
            t += dt;
        }
    }
    if !found {
        return vec4<f32>(0.0);
    }

    let travelled = distance(p0, hit_world);
    let hit_moved = f32(bitcast<u32>(hit_texel.b) & 255u) / 255.0;
    let spent = 1.0 - smoothstep(0.75, 1.0, f32(used) / f32(budget));
    let fade = own_fade * (1.0 - hit_moved) * spent
        * screen_reflection_fade(hit_px / extent, roughness, roughness_limit, dot(ray, v), travelled / reach);
    if fade <= 1e-4 {
        return vec4<f32>(0.0);
    }
    let hit_view_depth = reflection_view_depth(hit_texel.a);
    let blur_px = min(roughness * roughness * travelled / (hit_view_depth * reflection_frame.pixel.x),
        REFLECTION_MAX_BLUR * extent.y);
    let stored = reflection_sample_colour(hit_texel.rgb, hit_px, hit_view_depth, blur_px, entered_behind, pixel_position.xy);
    let radiance = stored.rgb / max(reflection_exposure.x, 1e-30);
    // One ray that lands on a lamp's body stands for a whole lobe on a rougher surface, and draws a
    // speck there. The lamp's own highlight already shows its light, so only a smooth surface
    // mirrors a body far above the exposure's white.
    let mirror = roughness * roughness;
    let brightest = max(0.3, 0.012 / max(mirror * mirror, 1e-6)) * max(reflection_exposure.y, 1e-30);
    let luminance = dot(radiance, vec3<f32>(0.2126, 0.7152, 0.0722));
    return vec4<f32>(radiance * min(1.0, brightest / max(luminance, 1e-30)), fade * stored.a);
}
