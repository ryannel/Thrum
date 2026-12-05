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
    // Older weight complement, older and newer extinction, packed physical slots.
    keys: vec4<f32>,
    // Grid side and the two key offsets into far_words. Side zero selects the column recipe.
    far_index: vec4<u32>,
    far_grid: vec4<f32>,
    far_bases: vec4<f32>,
    far_decks: vec4<f32>,
    far_words: array<vec4<u32>>,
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
    // Break the exposed transition into frays without cutting through
    // dense saddles or perforating the whole body of a waning bank.
    let edge = select(threshold,
        threshold * (0.69 + 0.29 * smoothstep(0.21, 0.44, profile)
            - 0.66 * smoothstep(0.30, 0.57, profile)),
        WEATHER_SHARED_KEYS);
    let surviving = clamp((profile - edge) / (1.0 - edge), 0.0, 1.0);
    if WEATHER_SHARED_KEYS && threshold > 0.0 {
        // Keep a dim, optically thin transition around the eroded shell.
        // Fade it to zero with the profile rather than hardening it at
        // the noise threshold. It can never exceed the uneroded bound.
        return max(pow(surviving, 0.77), 0.027 * profile * profile);
    }
    return pow(surviving, 0.6);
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
        // Local volumes share keys with the far index. The column recipe
        // stores the independently published keys after the fixed header.
        var material = weather_volume.keys;
        if !WEATHER_SHARED_KEYS {
            material = bitcast<vec4<f32>>(weather_volume.far_words[part.x + part.y * divisions.x]);
        }
        let first_column = part * size / divisions;
        let local = vec2<i32>(column - first_column) + vec2<i32>(floor(fract(uv) - 0.5));
        let atlas = vec2<i32>(first_column + 2u * part + 1u) + local;
        let blocks = level.atlas.w;
        let y = (point.y - level.metres.w) / level.metres.z;
        if y >= 0.0 && y < f32(blocks * 4u) {
            let slots = u32(material.w);
            let f = fract(uv - 0.5);
            let a = weather_key(atlas, level.atlas.z + (slots % 3u) * blocks, blocks * 4u, y - 0.5, f);
            let b = weather_key(atlas, level.atlas.z + (slots / 3u) * blocks, blocks * 4u, y - 0.5, f);
            result.x += weight * mix(material.y * weather_firm(a, threshold),
                                     material.z * weather_firm(b, threshold), material.x);
        }
        result.y += weight;
        if result.y >= 1.0 { break; }
    }
    return result;
}

// Transform within the conservative bin index. The atlas is independent of
// the near volume's moving origin and never interpolates across formations.
fn far_cloud_bin(point: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(floor(point / weather_volume.far_grid.z));
}

fn far_cloud_bin_valid(cell: vec2<i32>) -> bool {
    return all(cell >= vec2(0)) && all(cell < vec2(i32(weather_volume.far_index.x)));
}

fn far_cloud_range(cell: vec2<i32>, key: u32) -> vec2<u32> {
    let index = weather_volume.far_index[1u + key] + u32(cell.x) + u32(cell.y) * weather_volume.far_index.x;
    return weather_volume.far_words[index].xy;
}

fn far_cloud_word(range: vec2<u32>, lane: u32) -> u32 {
    return weather_volume.far_words[range.x + lane / 4u][lane % 4u];
}

const FAR_INTERVALS: u32 = PLUME_SIDE - 1u;
const FAR_L0: u32 = PLUME_SIDE * PLUME_SIDE * PLUME_SIDE;
const FAR_SIDE1: u32 = 1u + (FAR_INTERVALS >> 1u);
const FAR_SIDE2: u32 = 1u + (FAR_INTERVALS >> 2u);
const FAR_SIDE3: u32 = 1u + (FAR_INTERVALS >> 3u);
const FAR_L1: u32 = FAR_SIDE1 * FAR_SIDE1 * FAR_SIDE1;
const FAR_L2: u32 = FAR_SIDE2 * FAR_SIDE2 * FAR_SIDE2;
const FAR_L3: u32 = FAR_SIDE3 * FAR_SIDE3 * FAR_SIDE3;

struct FarCloud {
    local: vec3<f32>,
    rotation: vec2<f32>,
    scale: vec3<f32>,
    strength: f32,
    profile: u32,
    age: f32,
}

fn far_cloud_at(index: u32, point: vec3<f32>) -> FarCloud {
    let transform = weather_volume.far_words[index];
    let position = bitcast<vec4<f32>>(transform);
    let attributes = weather_volume.far_words[index + 1u];
    let horizontal = bitcast<vec4<f32>>(weather_volume.far_words[index + 2u]);
    let whole = vec2<f32>(bitcast<vec2<i32>>(transform.xz));
    let offset = (point.xz - whole) - vec2<f32>(attributes.zw) * (1.0 / 65536.0);
    let local = vec3(dot(offset, horizontal.xy), point.y - position.y,
                     dot(offset, vec2(-horizontal.y, horizontal.x)));
    let scale = vec3(horizontal.z * 0.5, 1.0 / position.w, horizontal.w * 0.5);
    return FarCloud(local, horizontal.xy, scale, bitcast<f32>(attributes.x),
                    weather_volume.far_words[index + 3u].x / FAR_L0, bitcast<f32>(attributes.y));
}

fn far_cloud_byte(profile: u32, offset: u32) -> f32 {
    let address = profile * (FAR_L0 + FAR_L1 + FAR_L2 + FAR_L3) + offset;
    let word = weather_volume.far_words[weather_volume.far_words[0].x + address / 16u][address / 4u % 4u];
    return f32((word >> (8u * (address % 4u))) & 255u) * (1.0 / 255.0);
}

fn far_cloud_mip(cell: FarCloud, uv: vec3<f32>, mip: u32, delay: f32) -> f32 {
    let profile = cell.profile;
    let side = 1u + (FAR_INTERVALS >> mip);
    let first = select(0u, FAR_L0, mip >= 1u)
        + select(0u, FAR_L1, mip >= 2u) + select(0u, FAR_L2, mip == 3u);
    let p = uv * f32(side - 1u);
    let lo = min(vec3<u32>(p), vec3(side - 2u));
    let f = p - vec3<f32>(lo);
    let offset = first + lo.x + side * (lo.z + side * lo.y);
    let slab = side * side;
    let low = mix(
        mix(far_cloud_byte(profile, offset), far_cloud_byte(profile, offset + 1u), f.x),
        mix(far_cloud_byte(profile, offset + side), far_cloud_byte(profile, offset + side + 1u), f.x), f.z);
    let high = mix(
        mix(far_cloud_byte(profile, offset + slab), far_cloud_byte(profile, offset + slab + 1u), f.x),
        mix(far_cloud_byte(profile, offset + slab + side), far_cloud_byte(profile, offset + slab + side + 1u), f.x), f.z);
    let step = 1.0 / f32(side - 1u);
    return mix(plume_life(low, f32(lo.y) * step, cell.age, delay),
        plume_life(high, f32(lo.y + 1u) * step, cell.age, delay), f.y);
}

fn far_cloud_profile(range: vec2<u32>, point: vec3<f32>, key: u32, footprint: f32) -> f32 {
    let cap = clamp((point.y - weather_volume.far_bases[key]) / weather_volume.far_bases.z, 0.0, 1.0);
    if cap == 0.0 { return 0.0; }
    var highest = 0.0;
    for (var lane = 0u; lane < range.y; lane++) {
        let cell = far_cloud_at(far_cloud_word(range, lane), point);
        let uv = cell.local * cell.scale + vec3(0.5, 0.0, 0.5);
        if any(uv <= vec3(0.0)) || any(uv >= vec3(1.0)) { continue; }
        let texels = footprint * f32(FAR_INTERVALS) * max(max(cell.scale.x, cell.scale.z), cell.scale.y);
        let mip = clamp(log2(max(texels, 1.0)), 0.0, 3.0);
        let lo = u32(mip);
        let delay = plume_crown_delay(2.0 * uv.xz - 1.0);
        var value = far_cloud_mip(cell, uv, lo, delay);
        if fract(mip) > 0.0 {
            value = mix(value, far_cloud_mip(cell, uv, lo + 1u, delay), fract(mip));
        }
        highest = max(highest, min(cap, value) * cell.strength);
    }
    return highest;
}

fn weather_far_heaped(point: vec3<f32>, footprint: f32, threshold: f32) -> f32 {
    let local = point - vec3(weather_volume.far_grid.x, 0.0, weather_volume.far_grid.y);
    let bin = far_cloud_bin(local.xz);
    if !far_cloud_bin_valid(bin) { return 0.0; }
    let k = weather_volume.keys;
    let older = far_cloud_profile(far_cloud_range(bin, 0u), local, 0u, footprint);
    if k.x == 0.0 { return k.y * weather_firm(older, threshold); }
    let newer = far_cloud_profile(far_cloud_range(bin, 1u), local, 1u, footprint);
    return mix(k.y * weather_firm(older, threshold), k.z * weather_firm(newer, threshold), k.x);
}

// Conservative distance to the next formation or horizontal bin boundary.
// Pad for near-volume filtering so both representations can share traversal.
fn weather_ray_interval(point: vec3<f32>, ray: vec3<f32>, deck: f32) -> vec2<f32> {
    return weather_ray_interval_with_apron(point, ray, deck, weather_volume.far_grid.w);
}

fn weather_ray_interval_with_apron(point: vec3<f32>, ray: vec3<f32>, deck: f32, apron: f32) -> vec2<f32> {
    if weather_volume.far_index.x == 0u || max(deck, max(weather_volume.far_decks.x, weather_volume.far_decks.y)) > 0.0 {
        return vec2(0.0, 1e20);
    }
    let local = point - vec3(weather_volume.far_grid.x, 0.0, weather_volume.far_grid.y);
    let spacing = weather_volume.far_grid.z;
    let bin = far_cloud_bin(local.xz);
    if !far_cloud_bin_valid(bin) { return vec2(0.0, 1e20); }
    let edge = (vec2<f32>(bin) + select(vec2(0.0), vec2(1.0), ray.xz >= vec2(0.0))) * spacing;
    let inverse = 1.0 / (max(abs(ray.xz), vec2(1e-7)) * select(vec2(-1.0), vec2(1.0), ray.xz >= vec2(0.0)));
    let exit = abs(edge - local.xz) * abs(inverse);
    let boundary = max(0.5, min(exit.x, exit.y));
    var next = boundary;
    var occupied_until = 0.0;
    let last = select(1u, 2u, weather_volume.far_index.y != weather_volume.far_index.z);
    for (var key = 0u; key < last; key++) {
        let range = far_cloud_range(bin, key);
        for (var lane = 0u; lane < range.y; lane++) {
            let cell = far_cloud_at(far_cloud_word(range, lane), local);
            let heading = cell.rotation;
            let direction = vec3(dot(ray.xz, heading), ray.y, dot(ray.xz, vec2(-heading.y, heading.x)));
            let width = vec3(0.5, 1.0, 0.5) / cell.scale;
            let lo = vec3(-width.x - apron, -apron, -width.z - apron);
            let hi = width + apron;
            let parallel = abs(direction) < vec3(1e-7);
            if any(select(vec3(false), cell.local != clamp(cell.local, lo, hi), parallel)) { continue; }
            let safe_direction = max(abs(direction), vec3(1e-7)) *
                select(vec3(-1.0), vec3(1.0), direction >= vec3(0.0));
            let a = (lo - cell.local) / safe_direction;
            let b = (hi - cell.local) / safe_direction;
            let enter = select(min(a, b), vec3(-1e20), parallel);
            let leave = select(max(a, b), vec3(1e20), parallel);
            let first = max(0.0, max(enter.x, max(enter.y, enter.z)));
            let end = min(leave.x, min(leave.y, leave.z));
            if first < end && first < boundary {
                if first < next { occupied_until = 0.0; }
                if first <= next {
                    next = first;
                    occupied_until = max(occupied_until, min(boundary, end));
                }
            }
        }
    }
    return vec2(next, max(next, occupied_until));
}
