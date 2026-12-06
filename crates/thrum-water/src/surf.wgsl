fn surf_shoaling(k0: f32, depth: f32) -> f32 {
    let kd = k0 * depth;
    if kd >= 20.0 { return 1.0; }
    var x = max(kd, sqrt(kd));
    for (var i = 0u; i < 6u; i++) {
        let t = tanh(x);
        x -= (x * t - kd) / (t + x * (1.0 - t * t));
    }
    let r = 2.0 * x;
    return sqrt(1.0 / (tanh(x) * (1.0 + r / sinh(r))));
}

fn section_row(row: i32, phase: f32) -> vec3<f32> {
    let size = i32(textureDimensions(breaker_section).x);
    let sample = fract(phase / SURF_TAU) * f32(size);
    let i = i32(floor(sample)) % size;
    let a = textureLoad(breaker_section, vec2(i, row), 0).xy;
    let b = textureLoad(breaker_section, vec2((i + 1) % size, row), 0).xy;
    return vec3(mix(a, b, fract(sample)), (b.y - a.y) * f32(size) / SURF_TAU);
}

fn surf_section(phase: f32, index: f32) -> vec3<f32> {
    let end = i32(textureDimensions(breaker_section).y) - 1;
    var lo = 0;
    var hi = end;
    while hi - lo > 1 {
        let i = (lo + hi) / 2;
        if index < textureLoad(breaker_section, vec2(0, i), 0).z {
            hi = i;
        } else {
            lo = i;
        }
    }
    let a = textureLoad(breaker_section, vec2(0, lo), 0).z;
    let b = textureLoad(breaker_section, vec2(0, hi), 0).z;
    return mix(section_row(lo, phase), section_row(hi, phase), clamp((index - a) / (b - a), 0.0, 1.0));
}

fn contour_plane(cell: Cell, stage: u32) -> vec3<f32> {
    let layer = i32(surf.bounds.w) + i32(stage);
    var result = vec3(0.0);
    for (var i = 0u; i < 4u; i++) {
        result += cell.weights[i] * textureLoad(surf_exposures, cell.corners[i], layer, 0).xyz;
    }
    return result;
}

fn shore_contour(cell: Cell, stages: StageBlend) -> vec3<f32> {
    let low = contour_plane(cell, stages.low);
    if stages.weight == 0.0 { return low; }
    return mix(low, contour_plane(cell, stages.high), stages.weight);
}

fn contour_short_weight(depth: f32, swash: f32, coverage: f32, thickness: f32) -> f32 {
    // Short geometry needs clearance in the outer overlap as well as the
    // inner profile. Leave shading normals to the pixel path.
    let depth_weight = smoothstep(0.85, 1.3, depth / swash);
    let clearance = smoothstep(0.12, 0.4, thickness / swash);
    return mix(1.0, depth_weight * clearance, smoothstep(0.0, 1.0, coverage));
}

struct SurfMoments {
    field: vec2<f32>,
    rate: vec2<f32>,
    re_vector: vec2<f32>,
    im_vector: vec2<f32>,
    horizontal: vec2<f32>,
    variance: f32,
}

fn surf_moments_lanes(point: vec2<f32>, cell: Cell, column: SurfColumn,
    floor_depth: f32, fade: f32, gain: f32, anchor: vec2<f32>, dt: f32, chop: f32,
    count: u32, local: bool, first: u32, stride: u32) -> SurfMoments {
    var result: SurfMoments;
    for (var i = first; i < count; i += stride) {
        let wave = surf_component(i);
        if wave.amplitude == 0.0 { continue; }
        let k0 = 1.0 / wave.inverse_k;
        let wavelength = SURF_TAU * wave.inverse_k;
        var amplitude = wave.amplitude * gain;
        var lag = 0.0;
        var vector = wave.vector;
        if cell.inside && wavelength >= 20.0 && wavelength <= 640.0 {
            var shore = ShoreSample(0.0, vec2(0.0), 1.0, true);
            if column.joined {
                shore = surf_join_sample(column.join, cell, point, wave.shore_sector, wavelength, local);
            } else if column.transformed {
                shore = shore_sample(cell, point, column.stages, wave.shore_sector, wavelength, local);
            }
            amplitude *= sqrt(max(0.0, shore.exposure));
            if shore.valid {
                lag = k0 * shore.lag;
                if local {
                    amplitude *= mix(1.0, wave_shoaling(k0, floor_depth), fade);
                    vector += k0 * shore.gradient;
                }
            }
        }
        let phase = dot(wave.vector, point - anchor) + wave.phase - wave.omega * dt + lag;
        let moment = amplitude * vec2(cos(phase), sin(phase));
        result.field += moment;
        result.rate += vec2(moment.y, -moment.x) * wave.omega;
        result.variance += 0.5 * amplitude * amplitude;
        if local {
            result.re_vector += moment.x * vector;
            result.im_vector += moment.y * vector;
            result.horizontal -= chop * moment.y * vector / max(length(vector), 1.0e-20);
        }
    }
    return result;
}

// The still-water contour keeps the approaching phase with no shoaling.
fn contour_phase(sample: SurfMoments, swash: f32) -> vec2<f32> {
    let field = sample.field;
    let rate = sample.rate;
    let variance = sample.variance;
    let envelope = length(field);
    if envelope == 0.0 { return vec2(0.0); }
    let scale = min(1.0, 0.6 * swash / (4.0 * sqrt(variance)));
    let u = clamp(scale * envelope / (SWASH_C * swash), 0.0, 1.0);
    let weight = u * u * (3.0 - 2.0 * u);
    let envelope_rate = dot(field, rate) / envelope;
    let q = field.x / envelope;
    let weight_rate = 6.0 * u * (1.0 - u) * scale * envelope_rate / (SWASH_C * swash);
    return vec2(q * weight, q * weight_rate + weight * (rate.x - q * envelope_rate) / envelope);
}

fn swash_wet_floor(thickness: f32, swash: f32) -> f32 {
    let floor = 0.08 * swash;
    let knee = 0.15 * swash;
    let t = clamp((thickness - floor) / knee, 0.0, 1.0);
    return select(floor + knee * t * t * (2.0 - t), thickness, t == 1.0);
}

struct SurfPoint {
    displacement: vec3<f32>,
    index: f32,
    phase: f32,
    loss: f32,
    variance: f32,
    direction: vec2<f32>,
    section_weight: f32,
    lip: f32,
    short_weight: f32,
    swash_rates: vec4<f32>, // slope xz, upward velocity, height change per metre of depth
    section_throw: vec2<f32>,
    phase_step: f32,
}

fn breaking_strength(sample: SurfPoint) -> f32 {
    return sample.section_weight * smoothstep(1.0, 1.35, sample.index);
}

fn breaking_face(sample: SurfPoint) -> f32 {
    return breaking_strength(sample) * smoothstep(-0.10, 0.30, sample.phase) *
        (1.0 - smoothstep(0.55, 0.90, sample.phase));
}

struct SurfColumn {
    valid: bool,
    depth: f32,
    floor_depth: f32,
    swash: f32,
    fade: f32,
    ratio: f32,
    contour: vec3<f32>,
    support: f32,
    inner: f32,
    cell: Cell,
    stages: StageBlend,
    transformed: bool,
    joined: bool,
    join: SurfJoin,
    empty: SurfPoint,
}

fn surf_column(point: vec2<f32>, body: u32, row: MapRow, stage: f32,
    heights: vec4<f32>, count: u32) -> SurfColumn {
    return surf_column_at(point, body, row, stage, heights, count, false);
}

fn surf_column_at(point: vec2<f32>, body: u32, row: MapRow, stage: f32,
    heights: vec4<f32>, count: u32, previous: bool) -> SurfColumn {
    var column: SurfColumn;
    var empty: SurfPoint;
    empty.short_weight = 1.0;
    if row.gains.x == 0.0 || heights.x == 0.0 || count == 0u {
        column.empty = empty;
        return column;
    }
    let cell = map_cell(point);
    let depth = select(1.0e30, row.water.x - cell.bed, cell.inside);
    let floor_depth = max(depth, surf.controls.x);
    let swash = min(map.swash.x * length(heights * row.gains), map.origin_spacing_margin.w);
    if depth + swash <= 0.0 {
        // With no remaining height and the section faded out, the input
        // variance is the plain layer's. Keep it for interpolation at the
        // wet edge, where the bed cuts the distant foam estimate.
        let rms = heights.x * row.gains.x * 0.25;
        empty.variance = rms * rms;
        column.empty = empty;
        return column;
    }
    let draw = SWASH_C * swash / (1.0 - SWASH_C);
    var fade = f32(depth > 0.0);
    if swash > 0.0 { fade = smoothstep(draw, 0.5 * swash, depth); }
    var record = surf.bodies[body];
    var stages: StageBlend;
    var join: SurfJoin;
    var joined = SURF_JOIN_ENABLED && cell.inside && map.bodies[body].layers.x == 2u;
    var direct_stage = stage;
    if joined {
        join = surf_join(point, cell, body, previous);
        for (var id = 0u; id < map.size_count_sea.z; id++) {
            if join.weights[id] == 1.0 {
                record = surf.bodies[id];
                direct_stage = surf_body_at(id, previous).level.y;
                joined = false;
                break;
            }
        }
    }
    let transformed = cell.inside && record.count > 0u;
    if transformed { stages = surf_stages(record, direct_stage); }
    let ratio = depth / max(swash, 1e-20);
    var contour = vec3(0.0);
    if swash > 0.0 && depth < 4.0 * map.origin_spacing_margin.w {
        if joined {
            for (var id = 0u; id < map.size_count_sea.z; id++) {
                let weight = join.weights[id];
                let receiver = surf.bodies[id];
                if weight > 0.0 && receiver.count > 0u {
                    let receiver_stage = surf_stages(receiver, surf_body_at(id, previous).level.y);
                    contour += weight * shore_contour(cell, receiver_stage);
                }
            }
        } else if transformed {
            contour = shore_contour(cell, stages);
        }
    }
    let support = smoothstep(0.0, 1.0, contour.z);
    let inner = support * (1.0 - smoothstep(0.35, 0.85, ratio));
    return SurfColumn(true, depth, floor_depth, swash, fade, ratio, contour, support, inner,
        cell, stages, transformed, joined, join, empty);
}

fn surf_column_moments(column: SurfColumn, point: vec2<f32>, row: MapRow, anchor: vec2<f32>,
    dt: f32, chop: f32, count: u32, local: bool, first: u32, stride: u32) -> SurfMoments {
    var position = point;
    var at = column.cell;
    if !local {
        position += column.contour.xy / column.contour.z;
        at = map_cell(position);
    }
    return surf_moments_lanes(position, at, column,
        column.floor_depth, column.fade, row.gains.x, anchor, dt, chop, count, local, first, stride);
}

fn surf_forward(
    point: vec2<f32>, body: u32, row: MapRow, stage: f32, anchor: vec2<f32>,
    dt: f32, chop: f32, heights: vec4<f32>, count: u32) -> SurfPoint {
    let column = surf_column(point, body, row, stage, heights, count);
    if !column.valid { return column.empty; }
    let ordinary = surf_column_moments(column, point, row, anchor, dt, chop, count, true, 0u, 1u);
    var swash_moments: SurfMoments;
    if column.inner > 0.0 {
        swash_moments = surf_column_moments(column, point, row, anchor, dt, chop, count, false, 0u, 1u);
    }
    return surf_column_result(column, point, row, chop, ordinary, swash_moments);
}

fn surf_column_result(column: SurfColumn, point: vec2<f32>, row: MapRow, chop: f32,
    ordinary: SurfMoments, swash_moments: SurfMoments) -> SurfPoint {
    let depth = column.depth;
    let floor_depth = column.floor_depth;
    let swash = column.swash;
    var fade = column.fade;
    let ratio = column.ratio;
    let contour = column.contour;
    let support = column.support;
    let inner = column.inner;
    let field = ordinary.field;
    let variance = ordinary.variance;
    var horizontal = ordinary.horizontal;
    let amplitude = length(field);
    let phase = atan2(field.y, field.x);
    let index = 2.0 * amplitude / (surf.controls.y * floor_depth);
    let scale = min(1.0, 0.6 * max(0.0, depth + swash) / max(4.0 * sqrt(variance), 1.0e-30));
    let gradient = field.x * ordinary.re_vector + field.y * ordinary.im_vector;
    let gradient_length = length(gradient);
    let direction = gradient / max(gradient_length, 1.0e-20);
    let phase_step = gradient_length / max(dot(field, field), 1.0e-20);
    var height = field.x;
    var lip = 0.0;
    var section_throw = vec2(0.0);
    if fade > 0.0 && index > 0.0 {
        let section = surf_section(phase, index);
        height = mix(height, section.x * amplitude, fade);
        section_throw = section.y * amplitude * fade * direction;
        horizontal += section_throw;
        // Project the front-face tangent along its local direction of travel.
        // A forward departure alone also occurs on sections that never fold.
        let tangent = 1.0 + phase_step * amplitude * scale *
            (fade * section.z - chop * cos(phase));
        lip = smoothstep(0.0, 0.35, -tangent) * f32(section.y > 0.0);
    }
    // The swash is below the section's fade interval. Its leading-order
    // slope comes from the arriving phase and the local depth limiter.
    var height_per_depth = select(0.0, scale * height / max(depth + swash, 1e-20), scale < 1.0);
    var slope = -scale * ordinary.im_vector;
    var height_dt = scale * ordinary.rate.x;
    height *= scale;
    horizontal *= scale;
    section_throw *= scale;
    var short_weight = 1.0;
    if support > 0.0 {
        horizontal *= 1.0 - inner;
        section_throw *= 1.0 - inner;
        if inner > 0.0 {
            let q = contour_phase(swash_moments, swash);
            let factor = SWASH_C * (depth + swash);
            height = mix(height, factor * q.x, inner);
            height_dt = mix(height_dt, factor * q.y, inner);
            height_per_depth = mix(height_per_depth, SWASH_C * q.x, inner);
            slope *= 1.0 - inner;
            fade *= 1.0 - inner;
            lip *= 1.0 - inner;
        }
        var thickness = depth + height;
        if ratio > 0.35 {
            let displaced = map_cell(point + horizontal);
            if displaced.inside {
                thickness = row.water.x - displaced.bed + height;
                let merge = support * smoothstep(0.35, 0.45, ratio);
                let lift = merge * (swash_wet_floor(thickness, swash) - thickness);
                height += lift;
                thickness += lift;
            }
        }
        short_weight = contour_short_weight(depth, swash, contour.z, thickness);
    }
    return SurfPoint(vec3(horizontal.x, height, horizontal.y), index, phase,
        variance * (1.0 - scale * scale), variance, direction, fade, lip, short_weight,
        vec4(slope, height_dt, height_per_depth), section_throw, phase_step);
}
