// LIGHTING WP4: screen-space reflections marched inside the light step's glossy
// term against the view's kept copy of the last submitted frame.
//
// The ray is clipped to the image, then walked through the kept frame's nearest and farthest depths, a
// block of 64 x 64 pixels at a time, tile by tile of 8 x 8 only inside a block whose depths it could meet,
// and pixel by pixel only inside such a tile, so no reflected surface falls between two steps.
//
// Where a surface blurs what it reflects by more than two pixels lie apart, the four pixels of a quad
// follow one ray between them, a quarter of its way each, and each then looks up what its own ray
// meets at that distance. A mirror's pixels each follow their own ray, and so does a pixel that finds
// another surface there. Expects `forward/quad.wgsl` and `kept.wgsl`.
struct ScreenReflectionFrame {
    // World to the kept frame's raster clip space, and back.
    kept_view_proj: mat4x4<f32>,
    kept_inv_view_proj: mat4x4<f32>,
    // This frame's raster clip space to the frame before it; the copy pass reads it.
    current_to_previous: mat4x4<f32>,
    // Kept extent, sampling phase, whether a kept frame may be read.
    extent_phase_valid: vec4<u32>,
    // This frame's drawn extent, the row where the tiles start, and the column where their blocks do.
    drawn_tile_row: vec4<u32>,
    // Roughness limit, load budget, thickness and reach in metres.
    params: vec4<f32>,
    // Size of a pixel one metre away, in metres.
    pixel: vec4<f32>,
}

@group(1) @binding(40) var<uniform> reflection_frame: ScreenReflectionFrame;
// Rows above `drawn_tile_row.z`: depth, colour and how far the surface moved. From that row on: each
// tile's nearest and farthest depth, and beside them those of each block of 8 x 8 tiles.
@group(1) @binding(41) var reflection_image: texture_2d<u32>;

// What the surface's own motion adds to its place in the kept frame, in clip
// space: zero where nothing but the camera moved. The light step sets it.
var<private> reflection_own_motion: vec4<f32> = vec4<f32>(0.0);

const REFLECTION_EDGE_MARGIN: f32 = 0.12;
const REFLECTION_MIN_LIFT: f32 = 0.03;
const REFLECTION_LIFT_PIXELS: f32 = 1.5;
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

// What a search along a ray came to.
struct ReflectionMeeting {
    found: bool,
    // Whether the ray came in behind an edge.
    behind: bool,
    // The pixel of the kept frame that it met, and where in the frame exactly.
    texel: vec2<f32>,
    place: vec2<f32>,
    // How far it had gone, in metres, and the share of its loads it had spent.
    travelled: f32,
    spent: f32,
}

// What to ask for next, having come from one place in the image to another: the block of tiles where it is
// a new one, and otherwise the tile, since what the block told was not enough.
fn reflection_level(from_place: vec2<f32>, to_place: vec2<f32>) -> u32 {
    return select(1u, 2u, any(floor(from_place / 64.0) != floor(to_place / 64.0)));
}

// Follow the ray from `position` through one part of `parts` of its way across the kept frame.
// `own_motion` is `reflection_own_motion` there.
fn reflection_march(
    position: vec3<f32>,
    n: vec3<f32>,
    ray: vec3<f32>,
    own_motion: vec4<f32>,
    part: f32,
    parts: f32,
    budget: u32,
) -> ReflectionMeeting {
    var met = ReflectionMeeting(false, false, vec2<f32>(0.0), vec2<f32>(0.0), 0.0, 0.0);
    let thickness = reflection_frame.params.z;
    let reach = reflection_frame.params.w;
    let extent = vec2<f32>(reflection_frame.extent_phase_valid.xy);
    let last = vec2<i32>(reflection_frame.extent_phase_valid.xy) - vec2<i32>(1);

    // Start where the surface was in the kept frame, so a moving one cannot meet
    // its own last image.
    let from_clip = reflection_frame.kept_view_proj * vec4<f32>(position, 1.0) + own_motion;
    if from_clip.w <= 1e-4 {
        return met;
    }
    var origin = position;
    if dot(own_motion, own_motion) > 1e-10 {
        origin = reflection_kept_world(from_clip.xyz / from_clip.w);
    }

    // At a grazing angle the depth image is wrong by the ground a pixel covers. A
    // lift of that pixel's own size clears it at every distance.
    let lift = max(REFLECTION_MIN_LIFT, REFLECTION_LIFT_PIXELS * reflection_frame.pixel.x * from_clip.w);
    let p0 = origin + n * lift;
    let clip0 = reflection_frame.kept_view_proj * vec4<f32>(p0, 1.0);
    if clip0.w <= 1e-4 {
        return met;
    }
    var clip1 = reflection_frame.kept_view_proj * vec4<f32>(p0 + ray * reach, 1.0);
    if clip1.w < 0.05 {
        let denom = clip0.w - clip1.w;
        if abs(denom) < 1e-6 {
            return met;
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
    let t_first = max(max(min(ta.x, tb.x), min(ta.y, tb.y)), 0.0);
    let t_last = min(min(max(ta.x, tb.x), max(ta.y, tb.y)), 1.0);
    let dt = 1.0 / max(abs(dpx.x), abs(dpx.y));
    if t_last - t_first < dt {
        return met;
    }
    // Parts begin on a whole pixel, and each starts from the last pixel of the part before it.
    let steps = ceil((t_last - t_first) / dt / parts);
    let t_begin = t_first + part * steps * dt;
    let t_end = min(t_begin + steps * dt, t_last);

    var t = t_begin + 0.5 * dt;
    var t_before = max(t_begin - 0.5 * dt, t_first);
    var z_before = z0 + dz * t_before;
    let ahead = step(vec2<f32>(0.0), dpx);
    // Where each level lies in the image: the pixels, their tiles, and the blocks of tiles beside those.
    let tiles_at = vec2<i32>(0, i32(reflection_frame.drawn_tile_row.z));
    let blocks_at = tiles_at + vec2<i32>(i32(reflection_frame.drawn_tile_row.w), 0);
    // 0 for a pixel, 1 for a tile and 2 for a block. Every turn reads one of them, whichever each ray is
    // at, so that rays that are shaded together don't wait for one another's walks.
    var level = 1u;
    var t_walked = 0.0;
    for (var used = 0u; used < budget; used++) {
        if t >= t_end { break; }
        let place = px0 + dpx * t;
        let side = f32(1u << (3u * level));
        let cell = floor(place / side);
        let at = clamp(vec2<i32>(cell), vec2<i32>(0), last >> vec2<u32>(3u * level));
        let kept = textureLoad(reflection_image,
            at + select(select(blocks_at, tiles_at, level == 1u), vec2<i32>(0), level == 0u), 0).xy;
        if level > 0u {
            let leave = ((cell + ahead) * side - px0) / dpx;
            let t_leave = min(max(min(leave.x, leave.y), t) + 0.02 * dt, t_end);
            let z_leave = z0 + dz * t_leave;
            let depths = kept_depths(kept);
            let in_front = min(z_before, z_leave) > depths.x;
            let behind = reflection_view_depth(max(z_before, z_leave)) > reflection_view_depth(depths.y) + thickness;
            if depths.x <= 0.0 || in_front || behind {
                // The next pixel compares with the one before it, as inside a tile.
                t = t_leave;
                t_before = max(t_leave - dt, t_begin);
                z_before = z0 + dz * t_before;
                level = reflection_level(place, px0 + dpx * t);
            } else {
                level -= 1u;
                t_walked = t_leave;
            }
            continue;
        }
        let z = z0 + dz * t;
        let depth = kept_depth(kept);
        if depth > 0.0 && z <= depth
            && reflection_view_depth(max(z_before, z)) <= reflection_view_depth(depth) + thickness {
            let centre = (vec2<f32>(at) + 0.5) / extent;
            let world = reflection_kept_world(vec3<f32>(centre.x * 2.0 - 1.0, 1.0 - centre.y * 2.0, depth));
            let ray_world = reflection_kept_world(
                vec3<f32>(place.x / extent.x * 2.0 - 1.0, 1.0 - place.y / extent.y * 2.0, z));
            // A ray that leaves a surface cannot meet what lies in that surface.
            if dot(world - origin, n) > 0.25 * dot(ray_world - origin, n) {
                var t_hit = t;
                // A sloping front may stand a step's depth ahead of the ray's last place.
                let gap = reflection_view_depth(z_before) - reflection_view_depth(depth);
                let stride = abs(reflection_view_depth(z) - reflection_view_depth(z_before));
                if z_before > depth {
                    t_hit = mix(t_before, t, clamp((z_before - depth) / max(z_before - z, 1e-20), 0.0, 1.0));
                }
                met.found = true;
                met.behind = gap > stride + 0.02;
                met.texel = vec2<f32>(at);
                met.place = px0 + dpx * t_hit;
                met.travelled = distance(p0, world);
                met.spent = f32(used + 1u) / f32(budget);
                break;
            }
        }
        t_before = t;
        z_before = z;
        t += dt;
        if t >= t_walked { level = reflection_level(place, px0 + dpx * t); }
    }
    return met;
}

// How wide a lobe has to be, in pixels, for the pixels of a quad to gather it between them.
const REFLECTION_SHARED_BLUR: f32 = 3.0;
// How many taps each of them takes then, and a pixel that gathers a narrower one by itself.
const REFLECTION_SHARED_TAPS: u32 = 7u;
const REFLECTION_NARROW_TAPS: u32 = 8u;

// Colour round `place`, and in alpha how much of a rough reflection's edge it covers.
// A smooth surface filters between pixels. A rougher one gathers its lobe, which
// widens with the ray's length, so a reflection is sharp where it joins its object.
fn reflection_sample_colour(
    met_colour: vec3<f32>,
    place: vec2<f32>,
    view_depth: f32,
    blur_px: f32,
    entered_behind: bool,
    pixel_position: vec2<f32>,
    divided: bool,
) -> vec4<f32> {
    let last = vec2<i32>(reflection_frame.extent_phase_valid.xy) - vec2<i32>(1);
    let gather = blur_px > 0.75;
    // A ray that slipped in behind an edge shows that object's own colour, as a filter
    // between two pixels does. Only a lobe that met a front reaches what lies beyond it.
    let one_surface = entered_behind || !gather;
    let beside = select(max(reflection_frame.params.z, 0.1 * view_depth), 0.05 + 0.01 * view_depth, !gather);
    let corner = place - 0.5;
    let base = floor(corner);
    let fraction = corner - base;
    var together = false;
    var taps = select(4u, REFLECTION_LOBE_TAPS, gather);
    var pattern = REFLECTION_LOBE_TAPS;
    var first = 0u;
    var skip = 1u;
    var seed = pixel_position;
    if divided && gather { together = !quad_any(blur_px < REFLECTION_SHARED_BLUR); }
    if together {
        taps = REFLECTION_SHARED_TAPS;
        pattern = 4u * REFLECTION_SHARED_TAPS;
        first = quad_number();
        skip = 4u;
        seed = pixel_position - quad_place;
    } else if gather && blur_px < REFLECTION_SHARED_BLUR {
        taps = REFLECTION_NARROW_TAPS;
        pattern = REFLECTION_NARROW_TAPS;
    }
    seed += 5.588238 * f32(reflection_frame.extent_phase_valid.z);
    let turn = 6.2831853 * fract(52.9829189 * fract(dot(seed, vec2<f32>(0.06711056, 0.00583715))));
    // The colour with its weight, and how much of the lobe lies on a surface and on the sky.
    var sum = vec4<f32>(0.0);
    var cover = vec2<f32>(0.0);
    for (var tap = 0u; tap < taps; tap = tap + 1u) {
        let i = first + skip * tap;
        var at = vec2<i32>(0);
        var weight = 1.0;
        if gather {
            let angle = turn + 2.3999632 * f32(i);
            let radius = blur_px * sqrt(f32(i) / f32(pattern - 1u));
            at = vec2<i32>(floor(place + radius * vec2<f32>(cos(angle), sin(angle))));
        } else {
            let offset = vec2<f32>(f32(i & 1u), f32(i >> 1u));
            at = vec2<i32>(base + offset);
            let share = mix(vec2<f32>(1.0) - fraction, fraction, offset);
            weight = share.x * share.y;
        }
        let kept = textureLoad(reflection_image, clamp(at, vec2<i32>(0), last), 0).xy;
        let depth = kept_depth(kept);
        let away = reflection_view_depth(depth) - view_depth;
        if depth <= 0.0 {
            cover.y += select(weight, 0.0, one_surface);
        } else if away >= -beside && (away <= beside || !one_surface) {
            // Stored colour is already exposed: one glint must not outweigh its whole lobe.
            let colour = kept_colour(kept);
            let calm = weight / select(1.0, 1.0 + max(colour.r, max(colour.g, colour.b)), gather);
            sum += calm * vec4<f32>(colour, 1.0);
            cover.x += weight;
        }
    }
    if together {
        sum = quad_sum(sum);
        cover = quad_sum(vec4<f32>(cover, 0.0, 0.0)).xy;
    }
    if cover.x + cover.y <= 1e-4 {
        return vec4<f32>(met_colour, 1.0);
    }
    if cover.x <= 1e-4 {
        return vec4<f32>(0.0);
    }
    // Half a lobe on the sky is the silhouette itself, where a miss begins.
    return vec4<f32>(sum.rgb / sum.w, clamp(2.0 * cover.x / (cover.x + cover.y) - 1.0, 0.0, 1.0));
}

// The share of the loads that each pixel of a quad may spend on its quarter of the way. One of them
// may have most of the search, along a wall that the ray passes.
const REFLECTION_QUARTER: f32 = 0.75;

// Whether a surface blurs what it reflects by more than the pixels of its quad would differ. The four
// rays of a curved surface spread, and those of a flat one lie a pixel apart.
fn reflection_blurs(roughness: f32, ray: vec3<f32>, along: vec3<f32>) -> bool {
    return !quad_any(!(roughness * roughness > max(2.0 * distance(ray, along), 4.0 * reflection_frame.pixel.x)));
}

fn screen_reflection(
    world_position: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    ray: vec3<f32>,
    roughness: f32,
    pixel_position: vec4<f32>,
) -> vec4<f32> {
    if reflection_frame.extent_phase_valid.w == 0u {
        return vec4<f32>(0.0);
    }
    let surface = quad_surface(world_position, n, view.camera_xyz_time.xyz, pixel_position);
    let extent = vec2<f32>(reflection_frame.extent_phase_valid.xy);
    let roughness_limit = reflection_frame.params.x;

    // A surface gives way to the environment as it moves further by itself.
    let still = reflection_frame.kept_view_proj * vec4<f32>(world_position, 1.0);
    let moved = still + reflection_own_motion;
    let shift = (moved.xy / max(moved.w, 1e-4) - still.xy / max(still.w, 1e-4)) * vec2<f32>(extent.x / extent.y, 1.0);
    let own_fade = 1.0 - smoothstep(REFLECTION_MOVED_START, REFLECTION_MOVED_END, 0.5 * length(shift));
    // The middle of the image at no distance is the most any hit can keep.
    let most = own_fade * screen_reflection_fade(vec2<f32>(0.5), roughness, roughness_limit, dot(ray, v), 0.0);
    let wanted = roughness < roughness_limit && min(still.w, moved.w) > 1e-4 && most > 1e-4;

    var met: ReflectionMeeting;
    let budget = reflection_frame.params.y;
    let to_eye = normalize(quad_sum(vec4<f32>(v, 0.0)).xyz);
    let along = reflect(-to_eye, surface.normal);
    // Whether the pixels of the quad share what they met, and whether this one searches by itself.
    var divided = quad_shares;
    if divided {
        if !quad_any(wanted) {
            return vec4<f32>(0.0);
        }
        divided = reflection_blurs(roughness, ray, along);
    }
    var alone = !divided;
    // How far from the eye along the view lies what the pixel meets.
    var view_depth = 0.0;
    if divided {
        // The ray leaves from another of the four pixels in each picture. From their middle it would always
        // find, or always miss, what ends inside the quad, and the end would run in steps of two pixels.
        let mine = select(0.0, 1.0, quad_number() == ((3u * reflection_frame.extent_phase_valid.z) & 3u));
        let beside = quad_sum(mine * vec4<f32>(world_position - surface.position, 0.0)).xyz;
        let start = surface.position + quad_first(round(beside * QUAD_STEPS)) / QUAD_STEPS;
        met = reflection_march(start, surface.normal, along,
            0.25 * quad_sum(reflection_own_motion), f32(quad_number()), 4.0, u32(ceil(REFLECTION_QUARTER * budget)));
        // The first part that met something speaks for all.
        let who = u32(round(quad_sum(vec4<f32>(select(0.0, f32(1u << quad_number()), met.found))).x));
        if who == 0u {
            return vec4<f32>(0.0);
        }
        let speaks = select(0.0, 1.0, firstTrailingBit(who) == quad_number());
        let where_met = quad_sum(speaks * vec4<f32>(met.place, met.texel));
        let how_met = quad_sum(speaks * vec4<f32>(met.travelled, met.spent, select(0.0, 1.0, met.behind), 0.0));
        met = ReflectionMeeting(true, how_met.z > 0.5, round(where_met.zw), where_met.xy, how_met.x, how_met.y);
        view_depth = reflection_view_depth(kept_depth(textureLoad(reflection_image, vec2<i32>(met.texel), 0).xy));
        // Each pixel looks as far along its own ray. Where it finds another surface there, the end of one
        // runs between the two rays, and the pixel follows its own.
        let theirs = reflection_frame.kept_view_proj * vec4<f32>(start + along * met.travelled, 1.0);
        let own = reflection_frame.kept_view_proj * vec4<f32>(world_position + ray * met.travelled, 1.0);
        if min(theirs.w, own.w) > 0.05 {
            let turned = (own.xy / own.w - theirs.xy / theirs.w) * vec2<f32>(0.5, -0.5) * extent;
            let place = clamp(met.place + turned, vec2<f32>(0.0), extent - 0.001);
            let there = kept_depth(textureLoad(reflection_image, vec2<i32>(place), 0).xy);
            view_depth = max(view_depth + own.w - theirs.w, 0.01);
            alone = there <= 0.0
                || abs(reflection_view_depth(there) - view_depth) > max(reflection_frame.params.z, 0.05 * view_depth);
            met.place = place;
        }
        divided = !quad_any(alone);
    }
    if alone {
        if !wanted {
            return vec4<f32>(0.0);
        }
        met = reflection_march(world_position, n, ray, reflection_own_motion, 0.0, 1.0, u32(budget));
        if !met.found {
            return vec4<f32>(0.0);
        }
    }

    let kept = textureLoad(reflection_image, vec2<i32>(met.texel), 0).xy;
    if alone {
        view_depth = reflection_view_depth(kept_depth(kept));
    }
    let blur_px = min(roughness * roughness * met.travelled / (view_depth * reflection_frame.pixel.x),
        REFLECTION_MAX_BLUR * extent.y);
    let fade = own_fade * (1.0 - kept_moved(kept)) * (1.0 - smoothstep(0.75, 1.0, met.spent))
        * screen_reflection_fade(met.place / extent, roughness, roughness_limit, dot(ray, v),
            met.travelled / reflection_frame.params.w);
    let stored = reflection_sample_colour(
        kept_colour(kept), met.place, view_depth, blur_px, met.behind, floor(pixel_position.xy), divided);
    let radiance = stored.rgb / max(reflection_exposure.x, 1e-30);
    // One ray that lands on a lamp's body stands for a whole lobe on a rougher surface, and draws a
    // speck there. The lamp's own highlight already shows its light, so only a smooth surface
    // mirrors a body far above the exposure's white.
    let mirror = roughness * roughness;
    let brightest = max(0.3, 0.012 / max(mirror * mirror, 1e-6)) * max(reflection_exposure.y, 1e-30);
    let luminance = dot(radiance, vec3<f32>(0.2126, 0.7152, 0.0722));
    return vec4<f32>(radiance * min(1.0, brightest / max(luminance, 1e-30)), select(0.0, fade * stored.a, wanted));
}
