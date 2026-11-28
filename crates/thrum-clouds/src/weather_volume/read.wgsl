// Binding declarations live with the consumer. Each reader supplies a point
// relative to the air-frame origin it used when packing the level coordinates.
struct WeatherVolumeLevel {
    // Window origin in metres, voxel spacing and bottom altitude.
    metres: vec4<f32>,
    // Window origin wrapped to the part grid, first key layer, blocks per key.
    atlas: vec4<u32>,
}
struct WeatherVolumeView {
    // Level size, part columns, part rows and number of levels.
    grid: vec4<u32>,
    levels: array<WeatherVolumeLevel, 4>,
    // Older weight complement, older and newer extinction, newer texture key.
    parts: array<vec4<f32>>,
}

fn weather_voxel(atlas: vec2<i32>, first: u32, y: u32) -> f32 {
    let width = weather_volume.grid.x + 2u * weather_volume.grid.y;
    let depth = weather_volume.grid.x + 2u * weather_volume.grid.z;
    let value = weather_profiles[u32(atlas.x) + width * (u32(atlas.y) + depth * (first + y / 4u))];
    return f32((value >> (8u * (y % 4u))) & 255u) / 255.0;
}

fn weather_key(atlas: vec2<i32>, first: u32, height: u32, y: f32, f: vec2<f32>) -> f32 {
    let sample_y = clamp(y, 0.0, f32(height - 1u));
    let lo = u32(floor(sample_y));
    let hi = min(lo + 1u, height - 1u);
    var corners = vec4<f32>(0.0);
    for (var corner = 0u; corner < 4u; corner++) {
        let point = atlas + vec2<i32>(i32(corner & 1u), i32(corner >> 1u));
        corners[corner] = mix(weather_voxel(point, first, lo), weather_voxel(point, first, hi), fract(sample_y));
    }
    return mix(mix(corners.x, corners.y, f.x), mix(corners.z, corners.w, f.x), f.y);
}

fn weather_firm(profile: f32, threshold: f32) -> f32 {
    return pow(clamp((profile - threshold) / (1.0 - threshold), 0.0, 1.0), 0.6);
}

// Returns the portion of heaped density held in the volume and its weight.
// The caller joins the uncovered fraction with the mapped column form.
fn weather_heaped(point: vec3<f32>, threshold: f32) -> vec2<f32> {
    let size = weather_volume.grid.x;
    let divisions = weather_volume.grid.yz;
    var result = vec2<f32>(0.0);
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index];
        let uv = (point.xz - level.metres.xy) / level.metres.z;
        let edge = min(uv, f32(size) - uv);
        let s = clamp((min(edge.x, edge.y) - 0.5) / max(1.0, 0.15 * f32(size)), 0.0, 1.0);
        let weight = s * s * (3.0 - 2.0 * s) * (1.0 - result.y);
        if weight <= 0.0 { continue; }
        let column = (vec2<u32>(floor(uv)) + level.atlas.xy) % size;
        let part = ((column + 1u) * divisions - 1u) / size;
        let material = weather_volume.parts[part.x + part.y * divisions.x];
        let first_column = part * size / divisions;
        let local = vec2<i32>(column - first_column) + vec2<i32>(floor(fract(uv) - 0.5));
        let atlas = vec2<i32>(first_column + 2u * part + 1u) + local;
        let blocks = level.atlas.w;
        let y = (point.y - level.metres.w) / level.metres.z;
        if y >= 0.0 && y < f32(blocks * 4u) {
            let newer = u32(material.w);
            let f = fract(uv - 0.5);
            let a = weather_key(atlas, level.atlas.z + (1u - newer) * blocks, blocks * 4u, y - 0.5, f);
            let b = weather_key(atlas, level.atlas.z + newer * blocks, blocks * 4u, y - 0.5, f);
            result.x += weight * mix(material.y * weather_firm(a, threshold),
                                     material.z * weather_firm(b, threshold), material.x);
        }
        result.y += weight;
        if result.y >= 1.0 { break; }
    }
    return result;
}
