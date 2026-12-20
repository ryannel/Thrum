struct ShoreBody {
    stages: vec2<f32>,
    base: u32,
    count: u32,
}
struct SurfRecord {
    controls: vec4<f32>, // lag floor, ratio, cut cell, column tolerance
    bounds: vec4<f32>, // max throw, first throw index, minimum body level, first contour plane
    coarse: vec4<f32>, // fine cells per coarse cell, margin floor, bend factor
    transect: vec4<f32>, // offshore point, cross-shore unit axis
    carrier: vec4<f32>, // incident vector, amplitude, angular frequency
    reach: vec4<f32>, // datum, entry, spacing, panels
    strike: vec4<f32>, // first contact time, station, elevation, speed
    jet: vec4<f32>, // fall speed, void span, spectral columns, spectral rows
    beach: vec4<f32>, // start, overlap and the two spacings (m)
    strip: vec4<u32>, // cross-shore columns, rows, phases and first texture row
    bodies: array<ShoreBody, BODY_LIMIT>,
    shoaling: array<vec4<f32>, SHOALING_ROWS>,
}
@group(SURF_GROUP) @binding(SURF_FIRST) var<uniform> surf: SurfRecord;
@group(SURF_GROUP) @binding(SURF_FIRST + 1u) var surf_lags: texture_2d_array<f32>;
@group(SURF_GROUP) @binding(SURF_FIRST + 2u) var surf_exposures: texture_2d_array<f32>;
@group(SURF_GROUP) @binding(SURF_FIRST + 3u) var breaker_section: texture_2d<f32>;
@group(SURF_GROUP) @binding(SURF_FIRST + 4u) var bed_pyramid: texture_2d<f32>;

const SURF_TAU: f32 = 6.283185307179586;
const SWASH_C: f32 = 0.21213203435596425;

struct LagSample {
    value: f32,
    gradient: vec2<f32>,
    valid: bool,
}
struct ShoreSample {
    lag: f32,
    gradient: vec2<f32>,
    exposure: f32,
    valid: bool,
}
struct StageBlend {
    low: u32,
    high: u32,
    weight: f32,
}

fn surf_stages(body: ShoreBody, stage: f32) -> StageBlend {
    let z = clamp(stage, body.stages.x, body.stages.y);
    let last = body.count - 1u;
    let lo = min(u32(floor((z - body.stages.x) * 2.0)), last);
    let hi = min(lo + 1u, last);
    let low = body.stages.x + 0.5 * f32(lo);
    let high = min(body.stages.y, body.stages.x + 0.5 * f32(hi));
    let weight = select(0.0, (z - low) / max(1e-30, high - low), lo != hi);
    return StageBlend(body.base + lo, body.base + hi, clamp(weight, 0.0, 1.0));
}

fn lag_plane(cell: Cell, stage: u32, sector: u32, rung: u32) -> LagSample {
    let plane = sector * SURF_RUNGS + rung;
    let layer = i32(stage * SURF_LAG_LAYERS + plane / 4u);
    var corners = vec4(0.0);
    var complete = true;
    for (var i = 0u; i < 4u; i++) {
        let lag = textureLoad(surf_lags, cell.corners[i], layer, 0)[plane % 4u];
        if abs(lag) > 3.0e38 {
            if cell.weights[i] > 0.0 { return LagSample(0.0, vec2(0.0), false); }
            complete = false;
        } else {
            corners[i] = lag;
        }
    }
    let gradient = vec2(
        mix(corners.y - corners.x, corners.w - corners.z, cell.uv.y),
        mix(corners.z - corners.x, corners.w - corners.y, cell.uv.x)
    ) / map.origin_spacing_margin.z;
    return LagSample(dot(corners, cell.weights), select(vec2(0.0), gradient, complete), true);
}

fn lag_wavelength(cell: Cell, stage: u32, sector: u32, band: f32) -> LagSample {
    let rung = min(u32(floor(band)), SURF_RUNGS - 2u);
    let u = band - f32(rung);
    if u == 1.0 { return lag_plane(cell, stage, sector, rung + 1u); }
    let low = lag_plane(cell, stage, sector, rung);
    if u == 0.0 || !low.valid { return low; }
    let high = lag_plane(cell, stage, sector, rung + 1u);
    return LagSample(mix(low.value, high.value, u), mix(low.gradient, high.gradient, u), high.valid);
}

fn fitted_lag(cell: Cell, stages: StageBlend, sector: u32, band: f32) -> LagSample {
    if !cell.inside { return LagSample(0.0, vec2(0.0), true); }
    if stages.weight == 1.0 { return lag_wavelength(cell, stages.high, sector, band); }
    let low = lag_wavelength(cell, stages.low, sector, band);
    if stages.weight == 0.0 || !low.valid { return low; }
    let high = lag_wavelength(cell, stages.high, sector, band);
    return LagSample(mix(low.value, high.value, stages.weight), mix(low.gradient, high.gradient, stages.weight), high.valid);
}

fn shore_exposure(cell: Cell, stage: u32, sector: u32) -> f32 {
    let layer = i32(stage * SURF_EXPOSURE_LAYERS + sector / 4u);
    var exposure = 0.0;
    for (var i = 0u; i < 4u; i++) {
        exposure += cell.weights[i] * textureLoad(surf_exposures, cell.corners[i], layer, 0)[sector % 4u];
    }
    return exposure;
}

fn shore_sample(cell: Cell, point: vec2<f32>, stages: StageBlend, direction: u32,
    wavelength: f32, use_gradient: bool) -> ShoreSample {
    if !cell.inside || wavelength < 20.0 || wavelength > 640.0 {
        return ShoreSample(0.0, vec2(0.0), 1.0, cell.inside);
    }
    let sector = direction % SURF_SECTORS;
    let band = log2(wavelength / 20.0);
    var exposure = shore_exposure(cell, stages.low, sector);
    if stages.weight > 0.0 {
        exposure = mix(exposure, shore_exposure(cell, stages.high, sector), stages.weight);
    }
    let base = fitted_lag(cell, stages, sector, band);
    if !base.valid { return ShoreSample(0.0, vec2(0.0), exposure, false); }
    if !use_gradient { return ShoreSample(base.value, vec2(0.0), exposure, true); }
    let step = map.origin_spacing_margin.z * 0.01;
    // The model's symmetric difference equals the bilinear derivative
    // unless it crosses a cell boundary. Only those probes need more reads.
    var gradient = base.gradient;
    for (var axis = 0u; axis < 2u; axis++) {
        if cell.uv[axis] >= 0.01 && cell.uv[axis] <= 0.99 { continue; }
        gradient[axis] = 0.0;
        var offset = vec2(0.0);
        offset[axis] = step;
        let lo = fitted_lag(map_cell(point - offset), stages, sector, band);
        let hi = fitted_lag(map_cell(point + offset), stages, sector, band);
        if lo.valid && hi.valid { gradient[axis] = (hi.value - lo.value) / (2.0 * step); }
    }
    return ShoreSample(base.value, gradient, exposure, true);
}
