// A sea of cloud below the scene: a relief of billows, thick from a few metres under its surface on
// down. Each pixel walks to the relief and a little way in, so that what stands in the cloud fades
// into it, and the cloud is lit by the scene's own Sun, shadows, sky and air.
struct Sea {
    // The height of the highest billows, and how far below them the deepest hollow is, in metres.
    top: f32,
    deep: f32,
    // How far the wind has taken it.
    drift: vec2<f32>,
}
@group(2) @binding(0) var scene_depth: texture_depth_2d;
@group(3) @binding(0) var<uniform> sea: Sea;
@group(3) @binding(1) var billows: texture_2d<f32>;
@group(3) @binding(2) var billow_sampler: sampler;

struct Seen {
    @builtin(position) clip: vec4<f32>,
    // The light of the sky on what faces up, and on what faces down.
    @location(0) @interpolate(flat) above: vec3<f32>,
    @location(1) @interpolate(flat) below: vec3<f32>,
}

struct Output {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec4<f32>,
    @location(2) reactive: vec4<f32>,
}

// How much light the cloud takes from a ray in a metre, once the ray is well inside it.
const THICK: f32 = 0.3;
// How far under its surface the cloud is that thick, in metres.
const SOFT: f32 = 5.0;
// The mist that lies on it: how thick, and in how many metres of height it thins to a third.
const MIST: f32 = 0.0035;
const MIST_TALL: f32 = 7.0;
// Toward the horizon it gives way to the sky's own chart, which has its colour and hides its edge in
// haze: between these sines of the angle below the horizon, for what is further than these metres.
const LEVEL: vec2<f32> = vec2(0.012, 0.055);
const FAR: vec2<f32> = vec2(600.0, 3000.0);
const FURTHEST: f32 = 16000.0;
const WALK: u32 = 30u;
const WHITE: vec3<f32> = vec3(0.86, 0.87, 0.89);

@vertex fn sea_vertex(@builtin(vertex_index) index: u32) -> Seen {
    let corner = vec2(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    let at = vec3(view.camera_xyz_time.x, sea.top, view.camera_xyz_time.z);
    return Seen(vec4(corner, 0.0, 1.0), late_ambient(at, vec3(0.0, 1.0, 0.0), 1.0),
        late_ambient(at, vec3(0.0, -1.0, 0.0), 1.0));
}

// The height of the cloud's surface. `wide` is how much of it a pixel sees, in metres.
fn crest(at: vec2<f32>, wide: f32) -> f32 {
    let texels = f32(textureDimensions(billows).x);
    let far = textureSampleLevel(billows, billow_sampler,
        (at * mat2x2(0.8, 0.6, -0.6, 0.8) - sea.drift * 0.5) / 1730.0, log2(max(wide * texels / 1730.0, 1.0))).r;
    let near = textureSampleLevel(billows, billow_sampler,
        (at - sea.drift) / 410.0, log2(max(wide * texels / 410.0, 1.0))).r;
    let small = textureSampleLevel(billows, billow_sampler,
        (at * mat2x2(0.28, 0.96, -0.96, 0.28) - sea.drift * 1.5) / 83.0, log2(max(wide * texels / 83.0, 1.0))).r;
    return sea.top - sea.deep * (1.0 - (far * 0.42 + near * 0.4 + small * 0.18));
}

// How much of the mist over the cloud a ray goes through.
fn mist(from_y: f32, down: f32, along: f32) -> f32 {
    let from_up = max(from_y - sea.top + 0.5 * sea.deep, 0.0);
    let to_up = max(from_up - down * along, 0.0);
    let thin = exp(-to_up / MIST_TALL) - exp(-from_up / MIST_TALL);
    // What of the ray is under the top of the mist goes through all of it.
    let fall = max(down, 1e-3);
    let deep = max(along - from_up / fall, 0.0);
    return MIST * (MIST_TALL * thin / fall + deep);
}

// The Sun's light in a cloud, where the edge of a shadow is as wide as light strays: a few metres.
// Neighbouring pixels look at places between each other's, so that the edge has no steps.
fn soft_sunlight(at: vec3<f32>, spin: f32) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0u; i < 12u; i++) {
        let turn = (f32(i) + spin) * 2.3999632;
        let away = 7.0 * sqrt((f32(i) + spin) / 12.0);
        sum += late_sunlight(at + vec3(cos(turn) * away, 0.0, sin(turn) * away));
    }
    return sum / 12.0;
}

fn cloud_light(at: vec3<f32>, way: vec3<f32>, wide: f32, spin: f32, seen: Seen) -> vec3<f32> {
    let step = max(2.5, wide);
    let here = crest(at.xz, wide);
    let slope = vec2(crest(at.xz + vec2(step, 0.0), wide), crest(at.xz + vec2(0.0, step), wide)) - here;
    let normal = normalize(vec3(-slope.x, step, -slope.y));
    let sun = light.direction_to_light.xyz;
    // The billows toward the Sun shade the hollows behind them.
    var shade = 0.0;
    for (var i = 1u; i <= 4u; i++) {
        let off = step * (exp2(f32(i)) - 0.5);
        let over = crest(at.xz + sun.xz * off, max(wide, off * 0.3)) - (here + max(sun.y, 0.02) * off);
        shade = max(shade, over / (6.0 + 0.35 * off));
    }
    let hollow = clamp((here - sea.top) / sea.deep + 1.0, 0.0, 1.0);
    let open = 0.5 + 0.5 * smoothstep(0.35, 0.9, hollow);
    let facing = clamp((dot(normal, sun) + 0.3) / 1.3, 0.0, 1.0);
    // Light goes on a long way inside a cloud, so its shaded sides are never dark, and its edges
    // glow toward the Sun.
    let through = 0.3 + 0.7 * exp(-2.4 * max(shade, 0.0));
    // No billow shades another under a high Sun, and the cloud would look as flat as snow. What has
    // come down between them has come through more cloud.
    let sunk = 1.0 - 0.55 * smoothstep(0.5, 0.9, sun.y) * (1.0 - smoothstep(0.5, 1.0, hollow));
    let glow = 1.0 + 0.9 * pow(clamp(dot(way, sun), 0.0, 1.0), 8.0);
    let direct = soft_sunlight(at, spin) * (facing * through * sunk * glow);
    let around = mix(seen.below, seen.above, 0.5 + 0.5 * normal.y) * open;
    return WHITE * (direct + around) / 3.14159265;
}

@fragment fn sea_fragment(seen: Seen) -> Output {
    let pixel = vec2<i32>(seen.clip.xy);
    let uv = seen.clip.xy * view_aux.viewport_inv_viewport.zw;
    let ndc = uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let eye = view.camera_xyz_time.xyz;
    let deep_h = view_aux.inverse_view_proj * vec4(ndc, 1e-6, 1.0);
    let way = normalize(deep_h.xyz / deep_h.w - eye);
    let depth = textureLoad(scene_depth, pixel, 0);
    var end = FURTHEST;
    if depth > 0.0 {
        let h = view_aux.inverse_view_proj * vec4(ndc, depth, 1.0);
        end = min(end, length(h.xyz / h.w - eye));
    }
    let start = select(0.0, (sea.top - eye.y) / min(way.y, -1e-6), eye.y > sea.top);
    if eye.y > sea.top && way.y >= -1e-6 { discard; }
    // The angle of a pixel, as a slope.
    let fine = 2.0 / (view_aux.viewport_inv_viewport.y * length(vec3(view.unjittered_view_proj[0].y,
        view.unjittered_view_proj[1].y, view.unjittered_view_proj[2].y)));
    let level = length(way.xz);
    var along = start;
    var clear = 1.0;
    var middle = 0.0;
    var gap_before = 1.0;
    var step_before = 0.0;
    var arrived = false;
    for (var i = 0u; i < WALK && along < end && clear > 0.01; i++) {
        let at = eye + way * along;
        let wide = along * fine * 2.0;
        let gap = at.y - crest(at.xz, wide);
        if gap > 0.0 && !arrived {
            // No billow is steeper than this, but for a few that are only cut a little.
            step_before = max(gap / max(1.1 * level - way.y, 0.05), 0.5 + along * 0.002);
            along += step_before;
        } else if step_before > 0.0 {
            // Back to where it went in, so that the surface does not show the steps.
            along -= step_before * gap / min(gap - gap_before, -1e-4);
            step_before = 0.0;
            arrived = true;
        } else {
            arrived = false;
            let stride = min(1.5 + along * 0.004, end - along);
            let inside = clear * exp(-THICK * clamp((0.4 * stride - gap) / SOFT, 0.0, 1.0) * stride);
            middle += (clear - inside) * along;
            clear = inside;
            along += stride;
        }
        gap_before = gap;
    }
    // A ray that ran out of steps is where the cloud is thick or far.
    if along < end && clear > 0.01 {
        middle += clear * along;
        clear = 0.0;
    }
    let cover = 1.0 - clear;
    let reaches = select(end, middle / max(cover, 1e-4), cover > 0.004);
    let veil = 1.0 - exp(-mist(eye.y, -way.y, min(reaches, end)));
    let far = max(smoothstep(LEVEL.x, LEVEL.y, -way.y), 1.0 - smoothstep(FAR.x, FAR.y, reaches));
    let hides = (1.0 - (1.0 - cover) * (1.0 - veil)) * far;
    if hides < 0.002 { discard; }

    let world = eye + way * reaches;
    let air = late_air(world, seen.clip);
    let spin = fract(52.9829189 * fract(dot(seen.clip.xy, vec2(0.06711056, 0.00583715))));
    let lit = cloud_light(world, way, reaches * fine * 2.0, spin, seen) * air.transmission + air.scatter;
    let now = view.unjittered_view_proj * vec4(world, 1.0);
    let before = view.previous_view_proj * vec4(world, 1.0);
    let motion = (before.xy / max(before.w, 1e-3) - now.xy / max(now.w, 1e-3))
        * view_aux.viewport_inv_viewport.xy * vec2(0.5, -0.5);
    return Output(vec4(lit * (scene_storage_scale() * hides), hides), vec4(motion * cover, 0.0, cover),
        vec4(0.0));
}
