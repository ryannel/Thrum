// What made surfaces are grained with: wood, stone, plaster, cloth, rust and the stains of age, each
// as a square that meets its own other side. First come the height and the tones, then the lean and
// the occlusion from those heights.
struct Grain { layer: u32, a: u32, b: u32, c: u32 }
@group(0) @binding(0) var<uniform> grain: Grain;
@group(0) @binding(1) var tones: texture_storage_2d_array<rgba8unorm, write>;
@group(0) @binding(2) var leans: texture_storage_2d_array<rgba8unorm, write>;
@group(0) @binding(3) var<storage, read_write> raised: array<vec4<f32>>;

// A height in metres, a tone about a half, spots spread evenly from 0 to 1, and a roughness about a half.
struct Raised { height: f32, tone: f32, spots: f32, rough: f32 }

// A field that swings `wide` about zero, spread about evenly from 0 to 1.
fn evenly(value: f32, wide: f32) -> f32 { return smoothstep(-wide, wide, value); }

// A flat-sawn board, lying along x: 2 m of it by a quarter of one. So everything here is eight times
// as long as it is drawn.
fn wood(uv: vec2<f32>) -> Raised {
    var at = uv + vec2(0.0, 0.050 * fbm(uv, 2, 2, 0.35, 501u));
    var knotted = 0.0;
    var heart = 0.0;
    // The rings give way to a few knots.
    let knots = array<vec3<f32>, 3>(vec3(0.21, 0.30, 0.055), vec3(0.64, 0.71, 0.075), vec3(0.88, 0.16, 0.040));
    for (var index = 0u; index < 3u; index++) {
        var away = uv - knots[index].xy;
        away -= round(away);
        let far = length(away * vec2(4.2, 1.0)) / knots[index].z;
        let bulge = exp(-far * far * 0.42);
        at.y += sign(away.y + 1e-5) * bulge * knots[index].z * 0.72;
        knotted = max(knotted, 1.0 - smoothstep(0.35, 0.85, far));
        heart = max(heart, (1.0 - smoothstep(0.0, 1.0, far)) * (0.6 + 0.4 * sin(far * 21.0)));
    }
    // Pale early wood darkens slowly to the hard line of the late, in rings of uneven width.
    let ring = fract(9.0 * at.y + 0.9 * noise(vec2(0.0, at.y), 4, 511u) + 0.25 * noise(vec2(uv.x, at.y), 5, 513u));
    let late = smoothstep(0.10, 0.86, ring) * (1.0 - smoothstep(0.93, 1.0, ring));
    let fibre = fbm(vec2(uv.x * 2.0, uv.y * 11.0), 12, 3, 0.62, 521u);
    let long = fbm(vec2(uv.x, uv.y * 5.0), 6, 3, 0.55, 531u);
    // Pores, as short dark strokes.
    let pore = smoothstep(0.34, 0.62, noise(vec2(uv.x * 4.0, uv.y * 9.0), 17, 541u)) * (0.45 + 0.55 * late);
    var tone = 0.60 - 0.23 * late + 0.17 * fibre + 0.26 * long - 0.18 * pore;
    tone = mix(tone, 0.16 + 0.25 * (1.0 - heart), knotted);
    let height = 0.00012 * late - 0.00022 * pore + 0.00008 * fibre - 0.0002 * knotted;
    return Raised(height, tone, evenly(long + 0.4 * fibre, 0.55), 0.5 + 0.22 * pore - 0.12 * late + 0.12 * fibre);
}

// The broken face of a stone or a brick, 0.8 m of it.
fn stone(uv: vec2<f32>) -> Raised {
    let bent = uv + 0.03 * vec2(fbm(uv, 5, 4, 0.5, 601u), fbm(uv, 5, 4, 0.5, 611u));
    let large = fbm(bent, 6, 4, 0.5, 621u);
    let small = fbm(uv, 28, 4, 0.62, 631u);
    // Flakes that came away, each with an edge.
    let flakes = fbm(bent, 11, 3, 0.5, 641u) * 3.0;
    let ledge = (floor(flakes) + smoothstep(0.62, 0.95, fract(flakes))) / 3.0;
    let pits = stones(uv + 0.004 * small, 46, 651u);
    let wide = unit(pits.id >> 5u) - 0.62;
    let pit = (1.0 - smoothstep(0.05, 0.12 + 0.6 * wide, pits.near + 0.25 * small)) * step(0.0, wide) * (0.3 + 1.6 * wide);
    let speck = noise(uv, 151, 661u);
    let height = 0.0042 * large + 0.0032 * ledge + 0.0011 * small - 0.0016 * pit;
    let tone = 0.5 + 0.20 * large + 0.16 * small + 0.10 * ledge - 0.22 * pit + 0.10 * speck;
    return Raised(height, tone, evenly(fbm(bent, 4, 5, 0.55, 671u), 0.55), 0.5 + 0.18 * small - 0.1 * ledge);
}

// Plaster as a trowel leaves it, 1.6 m of it. Its spots are how far off the nearest crack is.
fn plaster(uv: vec2<f32>) -> Raised {
    let sweep = uv + 0.045 * vec2(noise(uv, 4, 701u), noise(uv, 4, 711u));
    let broad = fbm(sweep, 5, 3, 0.5, 721u);
    // Each stroke leaves a low ridge where the trowel lifted.
    let strokes = noise(sweep * vec2(1.0, 2.0), 9, 731u);
    let ridge = pow(1.0 - min(abs(strokes) * 2.2, 1.0), 5.0);
    let fine = fbm(uv, 60, 3, 0.65, 741u);
    let bent = uv + 0.03 * vec2(fbm(uv, 9, 4, 0.55, 751u), fbm(uv, 9, 4, 0.55, 761u));
    let shards = stones(bent, 4, 771u);
    let crack = shards.next - shards.near + 0.10 * (1.0 + noise(uv, 5, 781u));
    let height = 0.0016 * broad + 0.00055 * ridge + 0.00022 * fine;
    return Raised(height, 0.5 + 0.13 * broad + 0.11 * fine + 0.05 * ridge, saturate(crack * 2.2),
        0.5 + 0.2 * broad - 0.15 * ridge + 0.1 * fine);
}

// Sixty-four threads each way, over and under.
fn cloth(uv: vec2<f32>) -> Raised {
    let bent = uv + 0.0018 * vec2(noise(uv, 9, 801u), noise(uv, 9, 811u));
    let at = bent * 64.0;
    let cell = vec2<i32>(floor(at));
    let part = fract(at) - 0.5;
    let over = ((cell.x + cell.y) & 1) == 0;
    // Along the thread that lies on top, and across it.
    let on = select(part.yx, part, over);
    let thread = select(cell.x, cell.y, over);
    let own = pair(round_to(vec2(thread, select(0, 7, over)), 64), 821u);
    let round_ = sqrt(max(0.25 - on.y * on.y * 0.92, 0.0)) * 2.0;
    let arch = cos(on.x * 3.14159);
    let twist = 0.5 + 0.5 * sin((on.x * 2.2 + on.y * 3.0) * 6.2831853);
    let height = 0.0005 * (round_ * 0.7 + arch * 0.8) + 0.00005 * twist;
    let slub = fbm(select(uv.yx, uv, over) * vec2(1.0, 8.0), 8, 2, 0.5, 831u);
    let tone = 0.30 + 0.26 * round_ * arch + 0.14 * (own.x - 0.5) + 0.13 * slub + 0.06 * twist;
    return Raised(height, tone, evenly(slub, 0.6), 0.55);
}

// Iron that has rusted, a metre of it. Its spots are the order in which it rusts.
fn rust(uv: vec2<f32>) -> Raised {
    let bent = uv + 0.02 * vec2(fbm(uv, 8, 4, 0.6, 901u), fbm(uv, 8, 4, 0.6, 911u));
    let broad = fbm(bent, 4, 7, 0.66, 921u);
    let bloom = fbm(bent, 15, 5, 0.6, 931u);
    let pits = stones(bent, 60, 941u);
    let pit = 1.0 - smoothstep(0.05, 0.45, pits.near);
    let spots = evenly(broad + 0.45 * bloom + 0.12 * pit, 0.55);
    let height = 0.0007 * bloom + 0.0005 * fbm(uv, 70, 3, 0.7, 951u) - 0.0006 * pit;
    return Raised(height, 0.5 + 0.34 * bloom + 0.22 * fbm(uv, 50, 3, 0.65, 961u) - 0.12 * pit, spots, 0.5 + 0.3 * bloom);
}

// What years leave on anything, 2.4 m of it: stains, scratches that run one way, and the order in which
// a coat wears through.
fn wear(uv: vec2<f32>) -> Raised {
    let bent = uv + 0.05 * vec2(fbm(uv, 3, 4, 0.55, 1001u), fbm(uv, 3, 4, 0.55, 1011u));
    let stain = fbm(bent, 3, 6, 0.6, 1021u);
    var scratch = 0.0;
    for (var way = 0u; way < 3u; way++) {
        let turned = array<vec2<f32>, 3>(uv, vec2(uv.x + uv.y, uv.y), vec2(uv.x - uv.y * 2.0, uv.y))[way];
        let line = abs(noise(vec2(turned.x * 14.0, turned.y), 7, 1031u + way * 11u));
        let here = smoothstep(0.1, 0.5, noise(turned.yx, 9, 1041u + way * 13u));
        scratch = max(scratch, (1.0 - smoothstep(0.0, 0.05, line)) * here);
    }
    let coat = evenly(fbm(bent, 6, 7, 0.68, 1051u), 0.6);
    return Raised(0.0, evenly(stain, 0.5), coat, scratch);
}

fn raised_at(uv: vec2<f32>) -> Raised {
    switch grain.layer {
        case GRAIN_WOOD: { return wood(uv); }
        case GRAIN_STONE: { return stone(uv); }
        case GRAIN_PLASTER: { return plaster(uv); }
        case GRAIN_CLOTH: { return cloth(uv); }
        case GRAIN_RUST: { return rust(uv); }
        default: { return wear(uv); }
    }
}

fn spot(at: vec2<i32>) -> u32 {
    let side = i32(GRAIN_SIDE);
    let place = (at + side) % side;
    return u32(place.y) * GRAIN_SIDE + u32(place.x);
}

@compute @workgroup_size(8, 8) fn raise(@builtin(global_invocation_id) id: vec3<u32>) {
    let found = raised_at((vec2<f32>(id.xy) + 0.5) / f32(GRAIN_SIDE));
    raised[id.y * GRAIN_SIDE + id.x] = vec4(found.height, found.tone, found.spots, found.rough);
}

@compute @workgroup_size(8, 8) fn lean(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    let here = raised[spot(at)];
    let step = GRAIN_METRES[grain.layer] / f32(GRAIN_SIDE);
    let rise = vec2(raised[spot(at + vec2(1, 0))].x - raised[spot(at - vec2(1, 0))].x,
        raised[spot(at + vec2(0, 1))].x - raised[spot(at - vec2(0, 1))].x) / (2.0 * step);
    // The sky that a point still sees over what stands round it.
    var hidden = 0.0;
    for (var way = 0u; way < 8u; way++) {
        let turn = (f32(way) + 0.5) * 0.78539816;
        let along = vec2(cos(turn), sin(turn));
        var steepest = 0.0;
        for (var ring = 1u; ring <= 4u; ring++) {
            let far = round(along * (f32(ring * ring) + 0.5));
            steepest = max(steepest, (raised[spot(at + vec2<i32>(far))].x - here.x) / length(far * step));
        }
        hidden += steepest / sqrt(1.0 + steepest * steepest);
    }
    let normal = normalize(vec3(-rise, 1.0));
    // Where nothing stands out from something flat, what is left says how high it stands.
    textureStore(tones, id.xy, 0, vec4(here.yzw, 1.0 - hidden / 8.0));
    textureStore(leans, id.xy, 0, vec4(normal.xy * 0.5 + 0.5, saturate(0.5 + here.x * 60.0), 1.0));
}
