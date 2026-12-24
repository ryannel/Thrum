// Particles that face the eye or lie flat, streaks, and the pieces of lines, trails and skid marks.
struct Quad {
    a: vec3<f32>, wide_a: f32,
    b: vec3<f32>, wide_b: f32,
    colour: vec2<u32>, light: vec2<u32>,
    look: u32, seed: u32, extra: vec2<u32>,
}
@group(3) @binding(0) var<storage, read> quads: array<Quad>;

const FACING: u32 = 0u;
const STREAK: u32 = 1u;
const LYING: u32 = 2u;
const RIBBON: u32 = 3u;
const LYING_RIBBON: u32 = 4u;
const PUFF: u32 = 1u;
const FLAME: u32 = 2u;

struct Drawn {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // From -1 to 1 across a quad. Along a streak or line, in half widths from its first end.
    @location(1) local: vec2<f32>,
    // How far ahead of the eye.
    @location(2) far: f32,
    @location(3) opacity: f32,
    @location(4) @interpolate(flat) colour: vec4<f32>,
    @location(5) @interpolate(flat) light: vec4<f32>,
    // Its look, its seed, and its life from 0 to 1 as bits.
    @location(6) @interpolate(flat) look: vec3<u32>,
    // The way out of a flat one, which turns with the ground along a line, or the middle of any other, and
    // its size.
    @location(7) middle: vec4<f32>,
    // A line's length in half widths.
    @location(8) @interpolate(flat) long: f32,
    @location(9) @interpolate(flat) frame: vec4<f32>,
    // How far it moved since the last picture.
    @location(10) moved: vec3<f32>,
    // The light of the sky, and of all that sends it on, on a thing in the air: from above and from below.
    @location(11) @interpolate(flat) above: vec3<f32>,
    @location(12) @interpolate(flat) below: vec3<f32>,
}

fn unpack_way(packed: u32) -> vec3<f32> {
    let parts = vec3(packed & 1023u, (packed >> 10u) & 1023u, (packed >> 20u) & 1023u);
    return normalize(vec3<f32>(parts) / 511.5 - 1.0);
}

// Two ways square to a normal, as glam finds them: Duff and others, 2017.
fn across(n: vec3<f32>) -> mat2x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat2x3(vec3(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3(b, s + n.y * n.y * a, -n.y));
}

// The half width of a line at a place, never less than most of a pixel, and what is left of its
// colour when it is drawn wider than it is.
fn at_least_a_pixel(at: vec3<f32>, wide: f32) -> vec2<f32> {
    let m = view.unjittered_view_proj;
    let tall = length(vec3(m[0].y, m[1].y, m[2].y));
    let far = max(dot(vec4(m[0].w, m[1].w, m[2].w, m[3].w), vec4(at, 1.0)), 0.0);
    let least = 1.4 * far * picture.x / tall;
    let half_wide = max(0.5 * wide, least);
    return vec2(half_wide, clamp(0.5 * wide / max(half_wide, 1e-6), 0.0, 1.0));
}

@vertex fn quad_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Drawn {
    let quad = quads[index];
    let kind = quad.look & 15u;
    let corner = vec2(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let eye = view.camera_xyz_time.xyz;
    var drawn: Drawn;
    drawn.opacity = 1.0;
    drawn.look = vec3(quad.look, quad.seed & 0xffffu, bitcast<u32>(f32(quad.seed >> 16u) / 65535.0));
    drawn.local = corner;
    var at: vec3<f32>;
    if kind == FACING || kind == LYING {
        let origin_size = vec4(u16_pair(quad.extra.x), u16_pair(quad.extra.y));
        let half_wide = 0.5 * quad.wide_a;
        let size = vec2(half_wide, select(half_wide,
            half_wide * origin_size.w / max(origin_size.z, 1.0), (quad.look & 256u) != 0u));
        let m = view.unjittered_view_proj;
        var axes = mat2x3(normalize(vec3(m[0].x, m[1].x, m[2].x)), normalize(vec3(m[0].y, m[1].y, m[2].y)));
        if kind == LYING { axes = across(quad.b); }
        let turn = vec2(cos(quad.wide_b), sin(quad.wide_b));
        let flat_at = corner * size;
        at = quad.a + axes * vec2(turn.x * flat_at.x - turn.y * flat_at.y, turn.y * flat_at.x + turn.x * flat_at.y);
        drawn.middle = vec4(select(quad.a, quad.b, kind == LYING), quad.wide_a);
        if kind == FACING { drawn.moved = quad.a - quad.b; }
        drawn.frame = origin_size;
    } else {
        let end = vertex & 1u;
        let here = select(quad.a, quad.b, end == 1u);
        var wide = select(quad.wide_a, quad.wide_b, end == 1u);
        let run = quad.b - quad.a;
        var side = vec3(0.0);
        if kind == STREAK {
            wide = quad.wide_a;
            let across_run = cross(run, eye - 0.5 * (quad.a + quad.b));
            let m = view.unjittered_view_proj;
            // One that flies at the eye is as wide as it is long.
            side = select(normalize(vec3(m[0].x, m[1].x, m[2].x)), normalize(across_run),
                dot(across_run, across_run) > 1e-16);
            drawn.moved = -run * quad.wide_b;
        } else {
            side = unpack_way(select(quad.extra.x, quad.extra.y, end == 1u));
            let fades = u16_pair(quad.seed) / 65535.0;
            drawn.opacity = select(fades.x, fades.y, end == 1u);
        }
        let shape = at_least_a_pixel(here, wide);
        let long = length(run) / shape.x;
        at = here + side * (corner.y * shape.x);
        drawn.local = vec2(select(0.0, long, end == 1u), corner.y);
        if kind == STREAK {
            // Round ends.
            let along = select(normalize(cross(side, eye - quad.a)), run / max(length(run), 1e-6), length(run) > 1e-6);
            at += along * (corner.x * shape.x);
            drawn.local.x += corner.x;
        }
        drawn.long = long;
        drawn.opacity *= shape.y;
        drawn.middle = vec4(vec3(0.0), 2.0 * shape.x);
        if kind == LYING_RIBBON { drawn.middle = vec4(unpack_way(select(quad.light.x, quad.light.y, end == 1u)), wide); }
    }
    drawn.world = at;
    drawn.clip = view.view_proj * vec4(at, 1.0);
    drawn.far = drawn.clip.w;
    drawn.colour = vec4(unpack2x16float(quad.colour.x), unpack2x16float(quad.colour.y));
    if kind != LYING_RIBBON {
        drawn.light = vec4(unpack2x16float(quad.light.x), unpack2x16float(quad.light.y));
    }
    if (kind == FACING || kind == STREAK) && drawn.light.w < 1.0 {
        let open = f32((quad.look >> 16u) & 255u) / 255.0;
        drawn.above = late_ambient(quad.a, vec3(0.0, 1.0, 0.0), open);
        drawn.below = late_ambient(quad.a, vec3(0.0, -1.0, 0.0), open);
    }
    return drawn;
}

fn cell_noise(cell: vec2<i32>, seed: u32) -> f32 {
    var x = (bitcast<u32>(cell.x) * 0x9e3779b1u) ^ (bitcast<u32>(cell.y) * 0x85ebca77u) ^ (seed * 0xc2b2ae3du);
    x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
    x = (x ^ (x >> 12u)) * 0x297a2d39u;
    return f32((x ^ (x >> 15u)) >> 8u) / 16777215.0;
}

fn smooth_noise(at: vec2<f32>, seed: u32) -> f32 {
    let cell = vec2<i32>(floor(at));
    let f = fract(at);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(cell_noise(cell, seed), cell_noise(cell + vec2(1, 0), seed), w.x),
        mix(cell_noise(cell + vec2(0, 1), seed), cell_noise(cell + vec2(1, 1), seed), w.x), w.y);
}

// Billows from 0 to 1, about a half on the whole.
fn billows(at: vec2<f32>, seed: u32) -> f32 {
    return (smooth_noise(at, seed) * 4.0 + smooth_noise(at * 2.1 + 3.7, seed + 1u) * 2.0
        + smooth_noise(at * 4.3 + 9.2, seed + 2u)) / 7.0;
}

// How much of a particle's own shape covers a pixel, and how hot a flame is there.
fn shape(look: u32, local: vec2<f32>, seed: u32, life: f32) -> vec2<f32> {
    let r = length(local);
    if look == PUFF {
        let rough = billows(local * 1.7 + vec2(life * 0.5, life * 0.35), seed);
        let edge = r + (rough - 0.5) * 1.1;
        return vec2(smoothstep(0.92, 0.18, edge) * smoothstep(1.0, 0.8, r), 0.0);
    }
    if look == FLAME {
        let rough = billows(local * 2.3 + vec2(0.0, -life * 2.0), seed);
        // It is eaten from its edge as it dies.
        let heat = 1.0 - r + (rough - 0.5) * 1.2 - life * 0.5;
        // Hot gas shows through folds of cooler gas.
        let folds = billows(local * 2.9 + vec2(life * 1.3, 5.1), seed + 7u);
        return vec2(smoothstep(0.05, 0.6, heat) * smoothstep(1.0, 0.75, r),
            smoothstep(0.35, 0.8, folds + 0.3 * (1.0 - r) - 0.25 * life));
    }
    let soft = max(0.0, 1.0 - r * r);
    return vec2(soft * soft, 0.0);
}

@fragment fn quad_fragment(drawn: Drawn) -> Output {
    let kind = drawn.look.x & 15u;
    let look = (drawn.look.x >> 4u) & 7u;
    let life = bitcast<f32>(drawn.look.z);
    // How far one pixel reaches, asked before the kinds part.
    let reach = max(length(dpdx(drawn.local)), length(dpdy(drawn.local)));
    var tint = vec4(1.0);
    var hot = 0.0;
    if kind == RIBBON || kind == LYING_RIBBON {
        let v = abs(drawn.local.y);
        let soft = select(1.0 - smoothstep(0.35, 1.0, v), 1.0 - smoothstep(0.8, 1.0, v), kind == LYING_RIBBON);
        tint = vec4(soft);
    } else if (drawn.look.x & 256u) != 0u {
        var uv = drawn.local;
        if kind == STREAK { uv.x = 2.0 * (uv.x + 1.0) / (drawn.long + 2.0) - 1.0; }
        let size = drawn.frame.zw;
        let texel = drawn.frame.xy + (uv * vec2(0.5, -0.5) + 0.5) * size;
        tint = textureSampleLevel(sheet, sheet_sampler, texel / vec2<f32>(textureDimensions(sheet)),
            i32(drawn.look.x >> 24u), clamp(log2(max(reach * 0.5 * max(size.x, size.y), 1.0)), 0.0, 3.0));
    } else if kind == STREAK {
        let along = drawn.local.x - clamp(drawn.local.x, 0.0, drawn.long);
        tint = vec4(1.0 - smoothstep(0.25, 1.0, length(vec2(along, drawn.local.y))));
    } else {
        let own = shape(look, drawn.local, drawn.look.y, life);
        tint = vec4(own.x);
        hot = own.y;
    }
    let pixel = vec2<i32>(drawn.clip.xy);
    let scene = scene_place(pixel);
    var show = drawn.opacity * drawn.colour.a;
    var ground = vec3(0.0);
    var step_x = vec3(0.0);
    var step_y = vec3(0.0);
    if kind == LYING || kind == LYING_RIBBON {
        // It lies on whatever is there: a bump that stands out of it by a few centimetres wears it,
        // and it does not hang over an edge.
        ground = normalize(drawn.middle.xyz);
        step_x = step_on(pixel, scene.xyz, vec2(1, 0));
        step_y = step_on(pixel, scene.xyz, vec2(0, 1));
        let above = dot(scene.xyz - drawn.world, ground);
        show *= (1.0 - smoothstep(0.04, 0.05, above)) * smoothstep(-0.25, -0.1, above);
        // Nor does it climb what stands up from the ground.
        show *= smoothstep(0.5, 0.6, abs(dot(normalize(cross(step_x, step_y)), ground)));
    } else {
        let size = max(drawn.middle.w, 0.01);
        show *= clamp((scene.w - drawn.far) / (0.1 * size), 0.0, 1.0);
        if (drawn.look.x & 128u) == 0u { show *= clamp(drawn.far / 0.3, 0.0, 1.0); }
    }
    let cover = tint.a * show;
    if cover < 0.002 { discard; }

    // Light that a thing gives by itself is added, and a thing that shines as white paper does
    // hides nothing behind it.
    let glow = drawn.light.w;
    let dull = 1.0 - min(glow, 1.0);
    // Many flames would add up to white, and a red line before a bright wall to pink, so they do hide
    // what is behind them.
    let hides = select(dull, max(dull, 0.9), look == FLAME || kind == RIBBON);
    let base = drawn.colour.rgb * tint.rgb;
    let air = late_air(drawn.world, drawn.clip);
    var lit = vec3(0.0);
    var marked = vec3(0.0);
    if dull > 0.0 && (kind == LYING || kind == LYING_RIBBON) {
        marked = mark_colour(base / tint.a, drawn.clip.xy, scene.xyz, ground, step_x, step_y) * tint.a;
    } else if dull > 0.0 {
        let to_eye = normalize(view.camera_xyz_time.xyz - drawn.world);
        // A cloud of it is round, and light goes some way through it.
        var normal = to_eye;
        if kind == FACING {
            let out = (drawn.world - drawn.middle.xyz) / max(0.5 * drawn.middle.w, 1e-4);
            normal = normalize(out + to_eye * sqrt(max(0.05, 1.0 - dot(out, out))));
        }
        let round = 0.5 + 0.5 * dot(normal, light.direction_to_light.xyz);
        let around = mix(drawn.below, drawn.above, 0.5 + 0.5 * normalize(normal + vec3(0.0, 1.0, 0.0)).y);
        let falls = (around + late_sunlight(drawn.world) * (0.12 + 0.6 * round * round)) / HALF_TURN;
        lit = base * (falls + drawn.light.rgb) * air.transmission + air.scatter * tint.a;
    }
    // The hottest part of a flame is whiter than its colour, and its folds are dark.
    let bright = select(1.0, 0.1 + 0.9 * hot * hot, look == FLAME);
    let own = mix(base, vec3(max(base.r, max(base.g, base.b))) * tint.a, hot * hot * 0.3) * bright;
    let colour = ((lit * dull + own * (glow * white()) * air.transmission) * scene_storage_scale()
        + marked * dull) * show;

    let now = view.unjittered_view_proj * vec4(drawn.world, 1.0);
    let before = view.previous_view_proj * vec4(drawn.world - drawn.moved, 1.0);
    let motion = (before.xy / max(before.w, 1e-3) - now.xy / now.w)
        * view_aux.viewport_inv_viewport.xy * vec2(0.5, -0.5);
    let moves = select(0.0, cover, (drawn.look.x & 512u) != 0u);
    return Output(vec4(colour, cover * hides),
        vec4(motion * moves, 0.0, moves), vec4(cover, 0.0, 0.0, cover));
}
