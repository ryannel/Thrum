
struct HollowsRectangle {
    origin_spacing: vec4<f32>,
    size_offsets: vec4<u32>,
    optics_offset: vec4<u32>,
}
struct HollowsField {
    rectangles: array<HollowsRectangle, BODY_LIMIT>,
    cells: array<vec2<u32>>, // bed and label, current and previous levels, then optional optical types
}
@group(WATER_MAP_GROUP) @binding(18) var<storage, read> hollows: HollowsField;
const OPTICAL_EDGE = 0x80000000u;

fn hollows_cell_at(rectangle: HollowsRectangle, point: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(floor((point - rectangle.origin_spacing.xy) / rectangle.origin_spacing.z));
}

struct HollowOpticalType {
    sediment: vec4<f32>,
    bed_tint: vec3<f32>,
}

fn hollow_material(base: u32, label: u32) -> HollowOpticalType {
    let record = base + 4u*label;
    let sediment = bitcast<vec4<f32>>(vec4(hollows.cells[record], hollows.cells[record + 1u]));
    let tint = bitcast<vec4<f32>>(vec4(hollows.cells[record + 2u], hollows.cells[record + 3u]));
    return HollowOpticalType(sediment, tint.xyz);
}

// Quadratic reconstruction at cell centres. The weights on either
// side of a cell edge have the same value and first derivative.
fn hollow_weights(f: f32) -> vec3<f32> {
    return vec3(0.5 * (1.0 - f) * (1.0 - f), 0.5 + f * (1.0 - f), 0.5 * f * f);
}

fn hollows_optical_type(body: u32, point: vec2<f32>) -> HollowOpticalType {
    let rectangle = hollows.rectangles[body];
    let base = rectangle.optics_offset.x;
    let at = hollows_cell_at(rectangle, point);
    let surface = hollows_surface(rectangle, at);
    if base == NO_BODY || surface.label == NO_BODY {
        return HollowOpticalType(vec4(0.0), vec3(1.0));
    }
    let centre = hollow_material(base, surface.label);
    if !surface.edge { return centre; }
    let uv = fract((point - rectangle.origin_spacing.xy) / rectangle.origin_spacing.z);
    let wx = hollow_weights(uv.x);
    let wz = hollow_weights(uv.y);
    var own = wx.y * wz.y;
    var other_weight = 0.0;
    var scatter = vec3(0.0);
    var extinction = 0.0;
    var tint = vec3(0.0);
    // A flooded sill can join pools of different clarity. Interpolate
    // only the optical response, leaving levels and bed ownership exact.
    for (var z = -1; z <= 1; z++) {
        for (var x = -1; x <= 1; x++) {
            if x == 0 && z == 0 { continue; }
            let other = hollows_wet(rectangle, at + vec2(x, z));
            if other.label == NO_BODY || other.levels.x != surface.levels.x { continue; }
            // A corner alone cannot carry water across a dry sill.
            if x != 0 && z != 0 &&
                hollows_wet(rectangle, at + vec2(x, 0)).levels.x != surface.levels.x &&
                hollows_wet(rectangle, at + vec2(0, z)).levels.x != surface.levels.x { continue; }
            let weight = wx[x + 1] * wz[z + 1];
            if other.label == surface.label {
                own += weight;
                continue;
            }
            let material = hollow_material(base, other.label);
            // Mix coefficients per metre. The table stores the ratio
            // of backscatter to extinction, so clear water adds neither.
            other_weight += weight;
            scatter += weight * material.sediment.w * material.sediment.rgb;
            extinction += weight * material.sediment.w;
            tint += weight * material.bed_tint;
        }
    }
    if other_weight == 0.0 { return centre; }
    scatter += own * centre.sediment.w * centre.sediment.rgb;
    extinction += own * centre.sediment.w;
    // Renormalise over the wet support, including at the first join.
    let sum = own + other_weight;
    return HollowOpticalType(vec4(scatter / max(extinction, 1e-20), extinction / sum),
        (tint + own * centre.bed_tint) / sum);
}

struct HollowSurface {
    levels: vec2<f32>,
    label: u32,
    edge: bool,
}

fn hollows_wet(rectangle: HollowsRectangle, at: vec2<i32>) -> HollowSurface {
    let dry = HollowSurface(vec2(-1e30), NO_BODY, false);
    if any(at < vec2(0)) || any(at >= vec2<i32>(rectangle.size_offsets.xy)) { return dry; }
    let index = rectangle.size_offsets.z + u32(at.y)*rectangle.size_offsets.x + u32(at.x);
    let cell = hollows.cells[index];
    if cell.y == NO_BODY { return dry; }
    let label = cell.y & ~OPTICAL_EDGE;
    let levels = bitcast<vec2<f32>>(hollows.cells[rectangle.size_offsets.w + label]);
    if levels.x <= bitcast<f32>(cell.x) { return dry; }
    return HollowSurface(levels, label, (cell.y & OPTICAL_EDGE) != 0u);
}

fn hollows_surface(rectangle: HollowsRectangle, at: vec2<i32>) -> HollowSurface {
    var sample = hollows_wet(rectangle, at);
    if sample.label != NO_BODY { return sample; }
    for (var z = -1; z <= 1; z++) {
        for (var x = -1; x <= 1; x++) {
            let candidate = hollows_wet(rectangle, at + vec2(x, z));
            if candidate.levels.x > sample.levels.x { sample = candidate; }
        }
    }
    // At a dry margin preserve the selected sheet's material.
    sample.edge = false;
    return sample;
}

fn hollows_sample(point: vec2<f32>) -> MapAnswer {
    for (var id = 0u; id < map.size_count_sea.z; id++) {
        if map.bodies[id].layers.x != 3u { continue; }
        let rectangle = hollows.rectangles[id];
        let at = hollows_cell_at(rectangle, point);
        if any(at < vec2(0)) || any(at >= vec2<i32>(rectangle.size_offsets.xy)) {
            continue;
        }
        let index = rectangle.size_offsets.z + u32(at.y)*rectangle.size_offsets.x + u32(at.x);
        let bed = bitcast<f32>(hollows.cells[index].x);
        let level = hollows_surface(rectangle, at).levels.x;
        if level <= -1e30 {
            return MapAnswer(NO_BODY, MapRow(vec3(0.0), vec4(0.0)), bed, true);
        }
        return MapAnswer(id, MapRow(vec3(level, 0.0, 0.0), vec4(0.0)), bed, true);
    }
    return MapAnswer(NO_BODY, MapRow(vec3(0.0), vec4(0.0)), 0.0, false);
}
