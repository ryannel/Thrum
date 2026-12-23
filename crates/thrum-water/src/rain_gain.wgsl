struct RainSurface {
    lengths: vec4<f32>,
    canopy: vec4<f32>,
    grid: vec4<f32>,
    footprint_scale: vec4<f32>,
    streak: vec4<f32>,
    local_field: vec4<f32>,
    handover: vec4<f32>,
    region: vec4<f32>,
    tiles: vec4<f32>,
    wind: vec4<f32>,
    events: vec4<f32>,
    weather: vec4<f32>,
    weather_size: vec4<f32>,
    moving: vec4<f32>,
}
@group(3) @binding(20) var rain_columns: texture_2d<f32>;

fn rain_settings() -> RainSurface {
    let row = i32(textureDimensions(rain_columns).y) - 1;
    return RainSurface(textureLoad(rain_columns, vec2(0, row), 0),
        textureLoad(rain_columns, vec2(1, row), 0),
        textureLoad(rain_columns, vec2(2, row), 0),
        textureLoad(rain_columns, vec2(3, row), 0),
        textureLoad(rain_columns, vec2(4, row), 0),
        textureLoad(rain_columns, vec2(5, row), 0),
        textureLoad(rain_columns, vec2(6, row), 0),
        textureLoad(rain_columns, vec2(7, row), 0),
        textureLoad(rain_columns, vec2(8, row), 0),
        textureLoad(rain_columns, vec2(9, row), 0),
        textureLoad(rain_columns, vec2(10, row), 0),
        textureLoad(rain_columns, vec2(11, row), 0),
        textureLoad(rain_columns, vec2(12, row), 0),
        textureLoad(rain_columns, vec2(13, row), 0));
}

// Rate before shelter, first-hit transmission, receiver height, flux.
fn rain_tile(rain: RainSurface, point: vec2<f32>) -> vec4<f32> {
    let c = floor((point - rain.region.xy) / rain.region.z);
    if all(c >= vec2(0.0)) && all(c < rain.tiles.xy) {
        return canopy_load(rain_columns, u32(rain.tiles.z + c.y * rain.tiles.x + c.x));
    }
    let open = floor((point - rain.weather.xy) / rain.weather.z);
    if any(open < vec2(0.0)) || any(open >= rain.weather_size.xy) { return vec4(0.0); }
    return canopy_load(rain_columns, u32(rain.weather.w + open.y * rain.weather_size.x + open.x));
}

fn rain_weight(rain: RainSurface, point: vec2<f32>) -> f32 {
    let radius = length(point - rain.local_field.xy - 0.5 * rain.local_field.z);
    return 1.0 - smoothstep(rain.handover.x, rain.handover.y, radius);
}

fn rain_remaining(rain: RainSurface, point: vec2<f32>, rate: f32) -> f32 {
    return max(0.0, rate - rain_weight(rain, point) * min(rain.handover.z, rate));
}

fn rain_local(rain: RainSurface, point: vec2<f32>) -> vec3<f32> {
    if rain.local_field.w == 0.0 { return vec3(0.0); }
    let p = point - rain.local_field.xy;
    let d = length(p - 0.5 * rain.local_field.z);
    // The pair is world anchored. Fade the last texels before the sampler
    // can wrap a live crest onto the other side of the window.
    let weight = 1.0 - smoothstep(rain.handover.y, 0.5 * rain.local_field.z, d);
    return vec3(p / rain.local_field.z, weight);
}

fn rain_calm(rain: RainSurface, point: vec2<f32>, level: f32) -> f32 {
    let code = rain.footprint_scale.z;
    var offset = vec2(0.0);
    if code != 0.0 { offset = canopy_load(rain_columns, 0u).xy; }
    let p = (point - rain.canopy.xy) / rain.canopy.z - offset;
    let half_width = 0.5 * rain.canopy.w / rain.canopy.z;
    if any(p < vec2(-half_width)) || any(p >= rain.grid.xy + half_width) { return 1.0; }
    return canopy_exposure(rain_columns, vec3(point.x, level, point.y), rain.canopy,
        vec2<i32>(rain.grid.xy), select(0u, 1u, code != 0.0), code, vec2<i32>(offset), 0.0);
}

// Amplitude gains of the residual periodic waves and the total unresolved
// background. The complementary local share is already present in the
// per-impact field. The energy of independent contributions adds in squares.
fn rain_shares(rain: RainSurface, point: vec2<f32>, level: f32) -> vec2<f32> {
    if rain.tiles.x == 0.0 { return vec2(rain_calm(rain, point, level)); }
    if rain.handover.w <= 0.0 { return vec2(0.0); }
    let tile = rain_tile(rain, point);
    var rate = tile.x * tile.y;
    if rain.moving.y > 0.0 && rate > 0.0 {
        rate *= rain_moving(rain,vec3f(point.x,level,point.y),rain.wind.z);
    }
    return sqrt(vec2(rain_remaining(rain, point, rate), rate) / rain.handover.w);
}

fn rain_response(rain: RainSurface, index: u32) -> vec2<f32> {
    let dense_start = u32(rain.grid.x) * u32(rain.grid.y);
    let start = select(dense_start, u32(rain.footprint_scale.w), rain.footprint_scale.z != 0.0);
    return canopy_load(rain_columns, start + index).xy;
}

fn rain_gains(rain: RainSurface, point: vec2<f32>, row: SurfaceRow) -> vec2<f32> {
    let depth = row.level - row.bed;
    if rain.grid.w == 0.0 || depth <= 0.0 { return vec2(0.0); }
    let deepest = rain_response(rain, u32(rain.grid.z) - 1u);
    var response = deepest.y;
    var previous = rain_response(rain, 0u);
    for (var i = 1u; depth < deepest.x && i < u32(rain.grid.z); i += 1u) {
        let next = rain_response(rain, i);
        if depth < next.x {
            response = mix(previous.y, next.y, clamp((depth-previous.x)/(next.x-previous.x), 0.0, 1.0));
            break;
        }
        previous = next;
        response = next.y;
    }
    if row.bed < -1e29 { response = 1.0; }
    let maximum = 0.6 * (depth + row.swash) / max(rain.lengths.w, 1e-30);
    return min(response * rain_shares(rain, point, row.level), vec2(maximum));
}

fn rain_gain(point: vec2<f32>, row: SurfaceRow) -> f32 {
    return rain_gains(rain_settings(), point, row).x;
}
