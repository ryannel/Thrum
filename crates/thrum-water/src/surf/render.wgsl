struct SurfVertexSample {
    current: vec4<f32>,
    previous: vec4<f32>,
    film: vec2<u32>,
    unresolved_throw: vec2<u32>,
}
struct SurfWords {
    current:vec4<u32>,
    previous:vec4<u32>,
    film:vec2<u32>,
    unresolved_throw:vec2<u32>,
}
@group(3) @binding(13) var<storage, read> surf_cache: array<SurfWords>;
fn surf_record(i:u32)->SurfVertexSample {
    let v=surf_cache[i];
    return SurfVertexSample(bitcast<vec4<f32>>(v.current),bitcast<vec4<f32>>(v.previous),v.film,v.unresolved_throw);
}
fn visible_surf_sample(sample: vec4<f32>, packed_throw: u32) -> vec4<f32> {
    let shift = unpack2x16float(packed_throw);
    return sample - vec4(shift.x, 0.0, shift.y, 0.0);
}
fn surf_current(index: u32) -> vec4<f32> {
    let sample = surf_record(index);
    var value=visible_surf_sample(sample.current, sample.unresolved_throw.x);
    if PLUNGING_SURF { value.w=unpack2x16float(bitcast<u32>(sample.current.w)).y; }
    return value;
}
fn surf_drift(index:u32)->f32{
    return unpack2x16float(bitcast<u32>(surf_record(index).current.w)).x;
}
fn surf_previous(index: u32) -> vec4<f32> {
    let sample = surf_record(index);
    return visible_surf_sample(sample.previous, sample.unresolved_throw.y);
}
fn surf_short_weights(index: u32, plunge: bool) -> vec2<f32> {
    let film = surf_record(index).film;
    if plunge { return unpack4x8unorm(film.x).xy; }
    return bitcast<vec2<f32>>(film);
}

fn surf_horizons(index: u32) -> vec2<f32> {
    return unpack4x8unorm(surf_record(index).film.x).zw * 3.14159265;
}

fn surf_exit_plane(index: u32) -> vec4<f32> {
    return unpack4x8snorm(surf_record(index).film.y);
}

fn surf_breaking_index(point: vec2<f32>) -> f32 {
    if !SURF_SHORE_GRID_ENABLED { return 0.0; }
    let end = arrayLength(&surf_cache) - CAVITY_NODES - COATING_NODES - 1u;
    let size = surf_record(end).unresolved_throw;
    let span = vec2<f32>(map.size_count_sea.xy - 1u) * map.origin_spacing_margin.z;
    let uv = (point - map.origin_spacing_margin.xy) / span;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) { return 0.0; }
    let grid = uv * vec2<f32>(size - 1u);
    let first = min(vec2<u32>(grid), size - 2u);
    let f = grid - vec2<f32>(first);
    let base = end - size.x * size.y + first.y * size.x + first.x;
    let a = surf_record(base).current.w;
    let b = surf_record(base + 1u).current.w;
    let c = surf_record(base + size.x).current.w;
    let d = surf_record(base + size.x + 1u).current.w;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn surf_shore_strength(grid: vec2<f32>, size: vec2<u32>, offset: u32) -> f32 {
    if any(grid < vec2(0.0)) || any(grid > vec2<f32>(size - 1u)) { return 0.0; }
    let first = min(vec2<u32>(grid), size - 2u);
    let f = grid - vec2<f32>(first);
    let base = offset + first.y * size.x + first.x;
    let a = surf_record(base).current.z;
    let b = surf_record(base + 1u).current.z;
    let c = surf_record(base + size.x).current.z;
    let d = surf_record(base + size.x + 1u).current.z;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn surf_shore_face(point: vec2<f32>) -> f32 {
    let end = arrayLength(&surf_cache) - CAVITY_NODES - COATING_NODES - 1u;
    let size = surf_record(end).unresolved_throw;
    let span = vec2<f32>(map.size_count_sea.xy - 1u) * map.origin_spacing_margin.z;
    let uv = (point - map.origin_spacing_margin.xy) / span;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) { return 0.0; }
    let grid = uv * vec2<f32>(size - 1u);
    let first = min(vec2<u32>(grid), size - 2u);
    let f = grid - vec2<f32>(first);
    let offset = end - size.x * size.y;
    let base = offset + first.y * size.x + first.x;
    let a = surf_record(base);
    let b = surf_record(base + 1u);
    let c = surf_record(base + size.x);
    let d = surf_record(base + size.x + 1u);
    let wave = mix(mix(a.current.xyz, b.current.xyz, f.x), mix(c.current.xyz, d.current.xyz, f.x), f.y);
    if wave.z < 1.0e-5 { return 0.0; }
    // Filter the crest phase before applying the foam profile so the
    // front travels continuously between the bed lattice nodes.
    let phase = atan2(wave.y, wave.x) - BREAKING_FOAM_CENTRE;
    if phase >= BREAKING_FOAM_FACE_REACH || phase <= -BREAKING_FOAM_WAKE_REACH { return 0.0; }
    // Read one along-crest envelope for the whole cross-section. Starting
    // each probe at its fragment lets the direction across the face
    // change where the along-crest envelope ends.
    let gradient = mix(mix(a.previous.xy, b.previous.xy, f.x),
        mix(c.previous.xy, d.previous.xy, f.x), f.y) / wave.z;
    let cells_per_metre = vec2<f32>(size - 1u) / span;
    let to_crest = -phase * gradient * cells_per_metre / max(dot(gradient, gradient), 1e-8);
    let crest = grid + to_crest * min(1.0, 4.0 / max(length(to_crest), 1e-8));
    let in_cells = gradient * cells_per_metre;
    let tangent = vec2(-in_cells.y, in_cells.x) / max(length(in_cells), 1e-8);
    let near = 2.0 * tangent;
    let far = 7.0 * tangent;
    let nearby = min(surf_shore_strength(crest - near, size, offset),
        surf_shore_strength(crest + near, size, offset));
    let neighbourhood = min(surf_shore_strength(crest - far, size, offset),
        surf_shore_strength(crest + far, size, offset));
    let continuity = clamp(0.14 * wave.z + 0.34 * nearby + 0.52 * neighbourhood, 0.0, 1.0);
    let breakup = mix(0.24, 1.0, smoothstep(0.24, 0.76, foam_noise(point * 0.52)));
    return breaking_front_cover(phase, wave.z, continuity, breakup);
}
