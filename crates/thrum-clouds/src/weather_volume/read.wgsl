// Binding declarations live with the consumer. Each reader supplies a point
// relative to the air-frame origin it used when packing the level coordinates.
struct WeatherVolumeLevel {
    // Window origin in metres, voxel spacing and bottom altitude.
    metres: vec4<f32>,
    // A fine level: window origin wrapped to the part grid, first key layer,
    // blocks per key. A sparse coarse level: first page-table entry, bricks
    // a side, bricks in height and the pool's first layer.
    atlas: vec4<u32>,
    // Vertical voxel spacing and whether this is a sparse coarse level. A
    // fine level then has its height count; a coarse level its blend band in
    // voxels and the slots along a pool row.
    shape: vec4<f32>,
}
struct WeatherVolumeView {
    // Level size, part columns, part rows and number of levels.
    grid: vec4<u32>,
    levels: array<WeatherVolumeLevel, 8>,
    // Older weight complement, older and newer extinction, packed physical slots.
    keys: vec4<f32>,
    // Grid side, the two key offsets into far_words, and whether readers walk
    // the formations outside the fine levels. Side zero selects the column recipe.
    far_index: vec4<u32>,
    far_grid: vec4<f32>,
    far_bases: vec4<f32>,
    // Older and newer deck shares, and conservative altitude bounds in metres.
    far_decks: vec4<f32>,
    far_words: array<vec4<u32>>,
}

// weather_key, weather_brick and far_cloud_mip are supplied by read_textures.wgsl
// (hardware 3D textures when max_sampled_textures_per_shader_stage >= 18) or
// read_buffers.wgsl (portable 16-texture WebGPU fallback).

// The diagnostic selection: outside the fine levels, walk the formations
// listed for each sample's bin instead of reading the coarse levels.
fn weather_formation_walk() -> bool {
    return !WEATHER_HAS_COARSE || (RUNTIME_CHOICES && weather_volume.far_index.w != 0u);
}

// The older and newer keys at a fine level's sample.
fn weather_level_pair(level: WeatherVolumeLevel, atlas: vec2<i32>, y: f32, f: vec2<f32>,
                      slots: u32, need: vec2<bool>) -> vec2<f32> {
    let blocks = level.atlas.w;
    var pair = vec2(0.0);
    if need.x {
        pair.x = weather_key(atlas, level.atlas.z + (slots % 3u) * blocks, blocks * 4u, y - 0.5, f);
    }
    if need.y {
        pair.y = weather_key(atlas, level.atlas.z + (slots / 3u) * blocks, blocks * 4u, y - 0.5, f);
    }
    return pair;
}

const WEATHER_BRICK: f32 = 8.0;
const WEATHER_MISSING: u32 = 0xffffffffu;

struct WeatherCoarse {
    // Every key slot at the sample, read once.
    keys: vec4<f32>,
    // The level's share where it holds the sample; zero outside its window
    // or where its brick found no slot.
    weight: f32,
}

fn weather_page(entry: u32) -> u32 {
    return weather_volume.far_words[entry / 4u][entry % 4u];
}

// One page-table entry, then, in a resident brick, one filtered read of
// every key. An empty entry is clear air.
fn weather_coarse(level: WeatherVolumeLevel, point: vec3<f32>) -> WeatherCoarse {
    var result = WeatherCoarse(vec4(0.0), 0.0);
    let side = level.atlas.y;
    let layers = level.atlas.z;
    let p = (point.xz - level.metres.xy) / level.metres.z;
    let extent = f32(side) * WEATHER_BRICK;
    let edge = min(min(p.x, p.y), extent - max(p.x, p.y));
    if edge <= 0.0 { return result; }
    let s = clamp(edge / level.shape.z, 0.0, 1.0);
    result.weight = s * s * (3.0 - 2.0 * s);
    let y = (point.y - level.metres.w) / level.shape.x;
    if y < 0.0 || y >= f32(layers) * WEATHER_BRICK { return result; }
    let node = vec3(p.x, y, p.y);
    let brick = min(vec3<u32>(node / WEATHER_BRICK), vec3(side - 1u, layers - 1u, side - 1u));
    let entry = weather_page(level.atlas.x + brick.x + side * (brick.z + side * brick.y));
    if entry == 0u { return result; }
    if entry == WEATHER_MISSING {
        result.weight = 0.0;
        return result;
    }
    let local = clamp(node - vec3<f32>(brick) * WEATHER_BRICK, vec3(0.0), vec3(WEATHER_BRICK));
    result.keys = weather_brick(entry - 1u, local, level.atlas.w, u32(level.shape.w));
    return result;
}

// Pad for the filter of the coarsest level that contributes at a point, so
// the empty-space bounds keep the whole reconstructed margin.
fn weather_apron(point: vec3<f32>) -> f32 {
    var apron = weather_volume.far_grid.w;
    if !WEATHER_HAS_COARSE || weather_formation_walk() { return apron; }
    let size = f32(weather_volume.grid.x);
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index];
        if level.shape.y > 0.5 {
            // A sparse level's trilinear read spreads a formation by one voxel.
            let p = (point.xz - level.metres.xy) / level.metres.z;
            let extent = f32(level.atlas.y) * WEATHER_BRICK;
            if min(min(p.x, p.y), extent - max(p.x, p.y)) <= 0.0 { continue; }
            apron = max(apron, 2.0 * level.metres.z);
            if min(min(p.x, p.y), extent - max(p.x, p.y)) >= level.shape.z { break; }
            continue;
        }
        let uv = (point.xz - level.metres.xy) / level.metres.z;
        let edge = min(uv, size - uv);
        if min(edge.x, edge.y) <= 0.5 { continue; }
        if (min(edge.x, edge.y) - 0.5) >= max(1.0, 0.15 * size) { break; }
    }
    return apron;
}

// Returns the portion of heaped density held in the volume and its weight.
// The caller joins the uncovered fraction with the mapped column form.
fn weather_heaped_key(point: vec3<f32>, thresholds: vec2<f32>, single_key: bool) -> vec2<f32> {
    let size = weather_volume.grid.x;
    let divisions = weather_volume.grid.yz;
    var result = vec2<f32>(0.0);
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index];
        if WEATHER_HAS_COARSE && level.shape.y > 0.5 {
            if weather_formation_walk() { break; }
            let coarse = weather_coarse(level, point);
            let weight = coarse.weight * (1.0 - result.y);
            if weight <= 0.0 { continue; }
            let material = weather_volume.keys;
            let slots = u32(material.w);
            let pair = vec2(coarse.keys[slots % 3u], coarse.keys[slots / 3u]);
            if single_key {
                let use_new = material.x > 0.5;
                let ext = select(material.y, material.z, use_new);
                result.x += weight * ext * weather_firm(select(pair.x, pair.y, use_new), thresholds);
            } else {
                result.x += weight * mix(material.y * weather_firm(pair.x, thresholds),
                                         material.z * weather_firm(pair.y, thresholds), material.x);
            }
            result.y += weight;
            if result.y >= 1.0 { break; }
            continue;
        }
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
        let y = (point.y - level.metres.w) / level.shape.x;
        if y >= 0.0 && y < level.shape.z {
            let slots = u32(material.w);
            let f = fract(uv - 0.5);
            if single_key {
                let use_new = material.x > 0.5;
                let pair = weather_level_pair(level, atlas, y, f, slots, vec2(!use_new, use_new));
                let ext = select(material.y, material.z, use_new);
                result.x += weight * ext * weather_firm(select(pair.x, pair.y, use_new), thresholds);
            } else if material.x <= 0.0 {
                let a = weather_level_pair(level, atlas, y, f, slots, vec2(true, false)).x;
                result.x += weight * material.y * weather_firm(a, thresholds);
            } else if material.x >= 1.0 {
                let b = weather_level_pair(level, atlas, y, f, slots, vec2(false, true)).y;
                result.x += weight * material.z * weather_firm(b, thresholds);
            } else {
                let pair = weather_level_pair(level, atlas, y, f, slots, vec2(true));
                result.x += weight * mix(material.y * weather_firm(pair.x, thresholds),
                                         material.z * weather_firm(pair.y, thresholds), material.x);
            }
        }
        result.y += weight;
        if result.y >= 1.0 { break; }
    }
    return result;
}

fn weather_heaped(point: vec3<f32>, thresholds: vec2<f32>) -> vec2<f32> {
    return weather_heaped_key(point, thresholds, false);
}

// What the skin of the heaps is at a point: see `plume_thresholds`. The noise rolls up the heaps, and
// a turn of the weather moves the base from the older key's to the newer one's.
fn weather_thresholds(
    point: vec3<f32>, shape: texture_3d<f32>, noise: sampler,
    phase: vec4<f32>, strength: f32, footprint: f32, coarse_only: bool, held: vec2<f32>,
) -> vec2<f32> {
    let bases = weather_volume.far_bases;
    let height = point.y - mix(bases.x, bases.y, weather_volume.keys.x);
    // The march attribution's no-erosion arm: a mean threshold, with no read.
    if strength < 0.0 { return vec2(-0.15 * strength, plume_base_share(height)); }
    let rolled = vec3(point.x, point.y - bases.w, point.z);
    return plume_thresholds(rolled, height, shape, noise, phase, strength, footprint, !coarse_only, held);
}

// Whether the profiles that a sample needs lie deeper than any crease. The noise says nothing there,
// so it is not read, and the thresholds are those of solid cloud.
fn weather_solid(pair: vec2<f32>, need: vec2<bool>, y: f32, strength: f32, thresholds: ptr<function, vec2<f32>>) -> bool {
    if !WEATHER_SHARED_KEYS || strength < 0.0 { return false; }
    let bases = weather_volume.far_bases;
    let height = y - mix(bases.x, bases.y, weather_volume.keys.x);
    let shallow = pair < vec2(strength * plume_foot(height) + PLUME_EDGE.x);
    if any(need & shallow) { return false; }
    *thresholds = vec2(0.0, plume_base_share(height));
    return true;
}

fn weather_heaped_lazy(
    point: vec3<f32>, volume_point: vec3<f32>,
    shape: texture_3d<f32>, noise: sampler, phase: vec4<f32>, strength: f32,
    footprint: f32, coarse_only: bool, single_key: bool,
) -> vec2<f32> {
    let size = weather_volume.grid.x;
    let divisions = weather_volume.grid.yz;
    var result = vec2<f32>(0.0);
    var have_thresholds = false;
    var thresholds = vec2<f32>(0.0);
    var reach = 0.0;
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index];
        if WEATHER_HAS_COARSE && level.shape.y > 0.5 {
            if weather_formation_walk() { break; }
            // As the walk filters each formation by the footprint, up to four
            // profile cells, a coarse level finer than the footprint hands its
            // share to the next coarser one. The first coarse level's voxel is
            // about a cell, so the hand-off stops at four of its voxels.
            if reach == 0.0 { reach = 4.0 * level.metres.z; }
            let coarser = index + 1u < weather_volume.grid.w;
            let resolved = select(1.0, clamp(log2(level.metres.z / min(footprint, reach)) + 1.0, 0.0, 1.0), coarser);
            let coarse = weather_coarse(level, volume_point);
            let weight = coarse.weight * resolved * (1.0 - result.y);
            if weight <= 0.0 { continue; }
            let material = weather_volume.keys;
            let slots = u32(material.w);
            let pair = vec2(coarse.keys[slots % 3u], coarse.keys[slots / 3u]);
            let use_new = material.x > 0.5;
            var need = vec2((material.x < 1.0), (material.x > 0.0));
            if single_key { need = vec2(!use_new, use_new); }
            if any(select(vec2(0.0), pair, need) > vec2(0.0)) {
                if !have_thresholds && !weather_solid(pair, need, point.y, strength, &thresholds) {
                    let held = vec2(min(select(1.0, pair.x, need.x), select(1.0, pair.y, need.y)),
                                    max(select(0.0, pair.x, need.x), select(0.0, pair.y, need.y)));
                    thresholds = weather_thresholds(point, shape, noise, phase, strength, footprint, coarse_only, held);
                    // Another level of the volume may hold another profile here, and it takes these too.
                    have_thresholds = weight >= 1.0;
                }
                if single_key {
                    let ext = select(material.y, material.z, use_new);
                    result.x += weight * ext * weather_firm(select(pair.x, pair.y, use_new), thresholds);
                } else {
                    result.x += weight * mix(material.y * weather_firm(pair.x, thresholds),
                                             material.z * weather_firm(pair.y, thresholds), material.x);
                }
            }
            result.y += weight;
            if result.y >= 1.0 { break; }
            continue;
        }
        let uv = (volume_point.xz - level.metres.xy) / level.metres.z;
        let edge = min(uv, f32(size) - uv);
        let s = clamp((min(edge.x, edge.y) - 0.5) / max(1.0, 0.15 * f32(size)), 0.0, 1.0);
        let weight = s * s * (3.0 - 2.0 * s) * (1.0 - result.y);
        if weight <= 0.0 { continue; }
        let column = (vec2<u32>(floor(uv)) + level.atlas.xy) % size;
        let part = ((column + 1u) * divisions - 1u) / size;
        let material = weather_volume.keys;
        let first_column = part * size / divisions;
        let local = vec2<i32>(column - first_column) + vec2<i32>(floor(fract(uv) - 0.5));
        let atlas = vec2<i32>(first_column + 2u * part + 1u) + local;
        let y = (volume_point.y - level.metres.w) / level.shape.x;
        if y >= 0.0 && y < level.shape.z {
            let slots = u32(material.w);
            let f = fract(uv - 0.5);
            let use_new = material.x > 0.5;
            var need = vec2((material.x < 1.0), (material.x > 0.0));
            if single_key { need = vec2(!use_new, use_new); }
            let pair = weather_level_pair(level, atlas, y, f, slots, need);
            if any(select(vec2(0.0), pair, need) > vec2(0.0)) {
                if !have_thresholds && !weather_solid(pair, need, point.y, strength, &thresholds) {
                    let held = vec2(min(select(1.0, pair.x, need.x), select(1.0, pair.y, need.y)),
                                    max(select(0.0, pair.x, need.x), select(0.0, pair.y, need.y)));
                    thresholds = weather_thresholds(point, shape, noise, phase, strength, footprint, coarse_only, held);
                    // Another level of the volume may hold another profile here, and it takes these too.
                    have_thresholds = weight >= 1.0;
                }
                if single_key {
                    let ext = select(material.y, material.z, use_new);
                    result.x += weight * ext * weather_firm(select(pair.x, pair.y, use_new), thresholds);
                } else if material.x <= 0.0 {
                    result.x += weight * material.y * weather_firm(pair.x, thresholds);
                } else if material.x >= 1.0 {
                    result.x += weight * material.z * weather_firm(pair.y, thresholds);
                } else {
                    result.x += weight * mix(material.y * weather_firm(pair.x, thresholds),
                                             material.z * weather_firm(pair.y, thresholds), material.x);
                }
            }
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
                    weather_volume.far_words[index + 3u].x / (FAR_L0 + FAR_L1 + FAR_L2 + FAR_L3), bitcast<f32>(attributes.y));
}

// far_cloud_mip supplied by read_textures.wgsl or read_buffers.wgsl.

fn far_cloud_profile(range: vec2<u32>, point: vec3<f32>, footprint: f32) -> f32 {
    var highest = 0.0;
    for (var lane = 0u; lane < range.y; lane++) {
        let index = far_cloud_word(range, lane);
        let transform = weather_volume.far_words[index];
        let position = bitcast<vec4<f32>>(transform);
        let local_y = point.y - position.y;
        if local_y <= 0.0 || local_y >= position.w { continue; }
        let cell = far_cloud_at(index, point);
        var uv = cell.local * cell.scale + vec3(0.5, 0.0, 0.5);
        if uv.x <= 0.0 || uv.x >= 1.0 || uv.z <= 0.0 || uv.z >= 1.0 { continue; }
        uv.y /= plume_rise(cell.age, plume_crown_delay(2.0 * uv.xz - 1.0));
        if uv.y >= 1.0 { continue; }
        let texels = footprint * f32(FAR_INTERVALS) * max(max(cell.scale.x, cell.scale.z), cell.scale.y);
        let mip = clamp(log2(max(texels, 1.0)), 0.0, 2.0);
        let lo = u32(mip);
        var value = far_cloud_mip(cell, uv, lo);
        if fract(mip) > 0.0 {
            value = mix(value, far_cloud_mip(cell, uv, lo + 1u), fract(mip));
        }
        highest = max(highest, value);
    }
    return highest;
}

fn weather_far_heaped_key(point: vec3<f32>, footprint: f32, thresholds: vec2<f32>, single_key: bool) -> f32 {
    let local = point - vec3(weather_volume.far_grid.x, 0.0, weather_volume.far_grid.y);
    let bin = far_cloud_bin(local.xz);
    if !far_cloud_bin_valid(bin) { return 0.0; }
    let k = weather_volume.keys;
    if single_key {
        let key = select(0u, 1u, k.x > 0.5);
        let ext = select(k.y, k.z, k.x > 0.5);
        let v = far_cloud_profile(far_cloud_range(bin, key), local, footprint);
        return ext * weather_firm(v, thresholds);
    }
    let older = far_cloud_profile(far_cloud_range(bin, 0u), local, footprint);
    if k.x == 0.0 { return k.y * weather_firm(older, thresholds); }
    let newer = far_cloud_profile(far_cloud_range(bin, 1u), local, footprint);
    return mix(k.y * weather_firm(older, thresholds), k.z * weather_firm(newer, thresholds), k.x);
}

fn weather_far_heaped(point: vec3<f32>, footprint: f32, thresholds: vec2<f32>) -> f32 {
    return weather_far_heaped_key(point, footprint, thresholds, false);
}

fn weather_far_heaped_lazy(
    point: vec3<f32>, volume_point: vec3<f32>,
    shape: texture_3d<f32>, noise: sampler, phase: vec4<f32>, strength: f32,
    footprint: f32, coarse_only: bool, single_key: bool,
) -> f32 {
    let local = volume_point - vec3(weather_volume.far_grid.x, 0.0, weather_volume.far_grid.y);
    let bin = far_cloud_bin(local.xz);
    if !far_cloud_bin_valid(bin) { return 0.0; }
    let k = weather_volume.keys;
    if single_key {
        let key = select(0u, 1u, k.x > 0.5);
        let ext = select(k.y, k.z, k.x > 0.5);
        let v = far_cloud_profile(far_cloud_range(bin, key), local, footprint);
        if v <= 0.0 { return 0.0; }
        let thresholds = weather_thresholds(point, shape, noise, phase, strength, footprint, coarse_only, vec2(0.0, 1.0));
        return ext * weather_firm(v, thresholds);
    }
    let older = far_cloud_profile(far_cloud_range(bin, 0u), local, footprint);
    if k.x == 0.0 {
        if older <= 0.0 { return 0.0; }
        let thresholds = weather_thresholds(point, shape, noise, phase, strength, footprint, coarse_only, vec2(0.0, 1.0));
        return k.y * weather_firm(older, thresholds);
    }
    let newer = far_cloud_profile(far_cloud_range(bin, 1u), local, footprint);
    if older <= 0.0 && newer <= 0.0 { return 0.0; }
    let thresholds = weather_thresholds(point, shape, noise, phase, strength, footprint, coarse_only, vec2(0.0, 1.0));
    return mix(k.y * weather_firm(older, thresholds), k.z * weather_firm(newer, thresholds), k.x);
}

fn weather_may_have_deck(height: f32, deck: f32) -> bool {
    let bounds = weather_volume.far_decks;
    return max(deck, max(bounds.x, bounds.y)) > 0.0 && height >= bounds.z && height <= bounds.w;
}

// Conservative distance to the next formation or horizontal bin boundary.
// Pad for near-volume filtering so both representations can share traversal.
fn weather_ray_interval(point: vec3<f32>, ray: vec3<f32>, deck: f32) -> vec2<f32> {
    return weather_ray_interval_with_apron(point, ray, deck, weather_apron(point));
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
    let y_a = local.y;
    let y_b = local.y + ray.y * boundary;
    let y_min = min(y_a, y_b);
    let y_max = max(y_a, y_b);
    let last = select(1u, 2u, weather_volume.far_index.y != weather_volume.far_index.z);
    for (var key = 0u; key < last; key++) {
        let range = far_cloud_range(bin, key);
        for (var lane = 0u; lane < range.y; lane++) {
            let index = far_cloud_word(range, lane);
            let pos = bitcast<vec4<f32>>(weather_volume.far_words[index]);
            if y_max < pos.y - apron || y_min > pos.y + pos.w + apron { continue; }
            let cell = far_cloud_at(index, local);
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

// The sparse level whose page table bounds every level the heaped read blends
// at a point (WP47): a level whose window holds the point beyond its blend
// band and which resolves the footprint takes the read's whole share there.
// The first sparse level leaves the fine levels' interior empty, so it bounds
// only points outside the coarsest fine window; the others are never covered
// where a finer sparse level hands them no share. A brick is resident wherever
// a formation's filtered support reaches it at a held key, and a coarser
// level's support holds a finer level's, so an empty entry of the returned
// level is clear air for the whole read. Its occupancy masks bound the read
// too. A block whose nodes all hold zero bytes leaves a finer level, sparse or
// fine, only profiles under the erosion floor: a node is the filtered profile
// over at least its voxel, and a profile lobe that survives erosion spans at
// least a baked cell, so it raises every node within reach above 1/255.
// Returns the level count where no level bounds the point.
fn weather_page_level(point: vec3<f32>, footprint: f32) -> u32 {
    if !WEATHER_HAS_COARSE { return weather_volume.grid.w; }
    let size = f32(weather_volume.grid.x);
    var outside_fine = true;
    var first = true;
    var reach = 0.0;
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index];
        if level.shape.y <= 0.5 {
            let uv = (point.xz - level.metres.xy) / level.metres.z;
            let edge = min(min(uv.x, uv.y), size - max(uv.x, uv.y));
            outside_fine = edge <= 0.5;
            continue;
        }
        if reach == 0.0 { reach = 4.0 * level.metres.z; }
        let usable = !first || outside_fine;
        let p = (point.xz - level.metres.xy) / level.metres.z;
        let extent = f32(level.atlas.y) * WEATHER_BRICK;
        let edge = min(min(p.x, p.y), extent - max(p.x, p.y));
        let scale = min(footprint, reach);
        let last = index + 1u >= weather_volume.grid.w;
        first = false;
        if usable && edge > 0.0 && (edge >= level.shape.z + 1.0 || last)
            && (scale <= level.metres.z || last) {
            return index;
        }
    }
    return weather_volume.grid.w;
}

// The first word of the pool slots' occupancy masks, after the last level's
// page table.
fn weather_mask_base() -> u32 {
    let level = weather_volume.levels[weather_volume.grid.w - 1u];
    return level.atlas.x + level.atlas.y * level.atlas.y * level.atlas.z;
}

// Conservative empty-space bounds from the sparse levels' page tables and
// their bricks' occupancy masks (WP47), in the form `weather_ray_interval` returns:
// the distance to the first occupied cell and the end of the occupied run
// after it. A clear cell costs one entry, or one mask word, and no formation
// is walked. `distance` and `spread` give the read's footprint along the ray,
// which selects the bounding level.
fn weather_page_interval(point: vec3<f32>, ray: vec3<f32>, deck: f32,
                         distance: f32, spread: f32) -> vec2<f32> {
    if !WEATHER_HAS_COARSE || weather_volume.far_index.x == 0u || max(deck, max(weather_volume.far_decks.x, weather_volume.far_decks.y)) > 0.0 {
        return vec2(0.0, 1e20);
    }
    let sign = select(vec3(-1.0), vec3(1.0), ray >= vec3(0.0));
    let inverse = sign / max(abs(ray), vec3(1e-7));
    let masks = weather_mask_base();
    var t = 0.0;
    var start = -1.0;
    var run = 0.0;
    for (var step = 0u; step < 64u; step++) {
        let at = point + ray * t;
        // Inflate the footprint so a level hands over before the read does.
        let footprint = 1.1 * (distance + t) * spread;
        let index = weather_page_level(at, footprint);
        if index >= weather_volume.grid.w {
            // No level bounds the point: treat the rest as occupied.
            return vec2(select(t, start, start >= 0.0), 1e20);
        }
        let level = weather_volume.levels[index];
        let side = level.atlas.y;
        let layers = level.atlas.z;
        let voxel = vec3(level.metres.z, level.shape.x, level.metres.z);
        let node = vec3(at.x - level.metres.x, at.y - level.metres.w, at.z - level.metres.y) / voxel;
        let cell = floor(node / WEATHER_BRICK);
        // The cell's bounds in metres along the ray: a brick, or one of its
        // blocks; above or below the level's bricks the open slab beyond them.
        var lo = cell * WEATHER_BRICK * voxel;
        var hi = lo + WEATHER_BRICK * voxel;
        var empty = true;
        if cell.y < 0.0 {
            lo.y = -1e20;
            hi.y = 0.0;
        } else if cell.y >= f32(layers) {
            lo.y = f32(layers) * WEATHER_BRICK * voxel.y;
            hi.y = 1e20;
        } else {
            let brick = vec3<u32>(min(cell, vec3(f32(side - 1u), f32(layers - 1u), f32(side - 1u))));
            let entry = weather_page(level.atlas.x + brick.x + side * (brick.z + side * brick.y));
            // A brick left without a slot reads the next coarser level, so it
            // is bounded as occupied.
            empty = entry == 0u;
            if entry != 0u && entry != WEATHER_MISSING {
                let block = clamp(floor((node - cell * WEATHER_BRICK) * 0.5), vec3(0.0), vec3(3.0));
                lo += block * 2.0 * voxel;
                hi = lo + 2.0 * voxel;
                let bit = u32(block.x) + 4u * (u32(block.z) + 4u * u32(block.y));
                let word = weather_page(masks + 2u * (entry - 1u) + bit / 32u);
                empty = (word & (1u << (bit % 32u))) == 0u;
            }
        }
        let local = node * voxel;
        let exit_planes = (select(lo, hi, ray >= vec3(0.0)) - local) * inverse;
        let exit = t + max(0.5, min(exit_planes.x, min(exit_planes.y, exit_planes.z)));
        if empty {
            if start >= 0.0 { return vec2(start, t); }
        } else {
            if start < 0.0 { start = t; }
            run += exit - t;
            if run >= 1600.0 { return vec2(start, exit); }
        }
        t = exit;
    }
    if start >= 0.0 { return vec2(start, t); }
    return vec2(t, t);
}
