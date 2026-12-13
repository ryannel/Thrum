// The local light cache (WP46). What the valley's local light taps produce
// depends on the place, the density field and the path direction, not on the
// view ray, so a compute pass runs the tap code at cache nodes and a lit
// sample reads it. The cache lies in the weather volume's own addressing: a
// toroidal grid beside each fine level, on the level's lattice, and a node
// brick for each slot of the coarse levels' brick pool, found through the
// same page tables. Each node holds three words:
//   0: daylight front depth, low-Sun front depth (two halves)
//   1: broad sky sample beyond the first interval, low-Sun filter offset
//   2: daylight segment / 820 m, sky escape, mean and smaller side
//      neighbour density / (2 x the type's extinction) (four bytes)
// Nothing of the Sun's colour, the phase, the view, the march's
// transmission, the sample's own extinction or the ground fog is held.
struct LightCache {
    // Selection (0 cache, 1 taps, 2 read-only cache), job count, flag base and brick base.
    head: vec4<u32>,
    // Fallbacks, deck samples, cumulative visible refreshes and peak nodes.
    counters: array<atomic<u32>, 4>,
    // Per weather-volume level: kind (0 none, 1 fine ready, 2 fine filling,
    // 3 coarse), data base, wrapped origin x and z; then the cache window's
    // shift in columns from the level's window, height count and the fine
    // level's column count.
    levels: array<vec4<u32>, 16>,
    // The type's extinction the neighbour densities are scaled by and the
    // fill footprint per metre of distance, then visible refresh enable.
    params: vec4<f32>,
    requests: array<atomic<u32>, LIGHT_REQUESTS>,
    words: array<u32>,
}

@group(2) @binding(23) var<storage, read_write> light_cache: LightCache;

const LIGHT_CACHE_NODE_WORDS: u32 = 3u;
const LIGHT_CACHE_BRICK_NODES: u32 = 5u;
const LIGHT_CACHE_SEGMENT: f32 = 820.0;

// The cached light at a sample, normalised by the weight the cache held.
struct CloudLightCacheSample {
    // Daylight front depth and segment length.
    day: vec2<f32>,
    // Low-Sun front depth and filter offset of the Sun path's tail.
    low: vec2<f32>,
    // Escape, mean and smaller side neighbour density.
    probes: vec3<f32>,
    sky_far: f32,
    // The share of the sample the cache held; the rest takes the Sun path alone.
    weight: f32,
}

fn cloud_light_cache_none() -> CloudLightCacheSample {
    return CloudLightCacheSample(vec2(0.0), vec2(0.0), vec3(0.0), 0.0, 0.0);
}

fn cloud_light_cache_selected() -> bool {
    return light_cache.head.x != 1u;
}

// Each visible lattice node has a single mailbox in this frame. Several
// pixels can name the same node without appending duplicate work. A hash
// collision only defers one refresh: the normal sweep still covers it.
// Store coordinates, never a pool slot that could be reused by next frame.
fn request_light(index: u32, at: vec3<u32>) {
    if any(at >= vec3(512u)) { return; }
    let key = ((index + 1u) << 27u) | (at.y << 18u) | (at.z << 9u) | at.x;
    // Change the pairing each frame. With a fixed hash, a stationary
    // foreground node can starve the same distant node until the sweep
    // arrives, leaving an entire strip of old highlights behind.
    var hash = (key + cloud.temporal.y * 0x9e3779b9u) * 0x7feb352du;
    hash = (hash ^ (hash >> 16u)) * 0x85ebca6bu;
    let bucket = (hash ^ (hash >> 13u)) % LIGHT_REQUESTS;
    if bucket != 0u { atomicStore(&light_cache.requests[bucket], key); }
}

// Decode one node into two four-component groups.
fn cloud_light_cache_node(word: u32) -> array<vec4<f32>, 2> {
    let a = unpack2x16float(light_cache.words[word]);
    let b = unpack2x16float(light_cache.words[word + 1u]);
    let c = unpack4x8unorm(light_cache.words[word + 2u]);
    return array(vec4(a, b), c);
}

fn cloud_light_cache_mix(x: array<vec4<f32>, 2>, y: array<vec4<f32>, 2>, t: f32) -> array<vec4<f32>, 2> {
    return array(mix(x[0], y[0], t), mix(x[1], y[1], t));
}

// One filtered read of eight nodes, addressed by the caller.
fn cloud_light_cache_filter(words: array<u32, 8>, f: vec3<f32>) -> array<vec4<f32>, 2> {
    let x00 = cloud_light_cache_mix(cloud_light_cache_node(words[0]), cloud_light_cache_node(words[1]), f.x);
    let x10 = cloud_light_cache_mix(cloud_light_cache_node(words[2]), cloud_light_cache_node(words[3]), f.x);
    let x01 = cloud_light_cache_mix(cloud_light_cache_node(words[4]), cloud_light_cache_node(words[5]), f.x);
    let x11 = cloud_light_cache_mix(cloud_light_cache_node(words[6]), cloud_light_cache_node(words[7]), f.x);
    return cloud_light_cache_mix(cloud_light_cache_mix(x00, x10, f.z), cloud_light_cache_mix(x01, x11, f.z), f.y);
}

fn cloud_light_cache_ready(slot: u32) -> bool {
    let word = light_cache.words[light_cache.head.z + slot / 32u];
    return (word & (1u << (slot % 32u))) != 0u;
}

// A fine level's cache read and weight, or zero weight where it holds none.
fn cloud_light_cache_fine(index: u32, level: WeatherVolumeLevel, point: vec3<f32>) -> vec4<f32> {
    let head = light_cache.levels[2u * index];
    let shape = light_cache.levels[2u * index + 1u];
    if head.x != 1u { return vec4(0.0); }
    let size = shape.w;
    let uv = (point.xz - level.metres.xy) / level.metres.z + vec2<f32>(bitcast<vec2<i32>>(shape.xy));
    let edge = min(uv, f32(size) - uv);
    let s = clamp((min(edge.x, edge.y) - 0.5) / max(1.0, 0.15 * f32(size)), 0.0, 1.0);
    return vec4(uv, (point.y - level.metres.w) / level.shape.x - 0.5, s * s * (3.0 - 2.0 * s));
}

fn cloud_light_cache_fine_read(index: u32, at: vec3<f32>) -> array<vec4<f32>, 2> {
    let head = light_cache.levels[2u * index];
    let shape = light_cache.levels[2u * index + 1u];
    let size = shape.w;
    let heights = shape.z;
    let node = at.xy - 0.5;
    let lo = vec2<u32>(max(floor(node), vec2(0.0)));
    let y = clamp(at.z, 0.0, f32(heights - 1u));
    let y0 = min(u32(y), heights - 1u);
    let y1 = min(y0 + 1u, heights - 1u);
    let x = vec2((head.z + lo.x) % size, (head.z + lo.x + 1u) % size);
    let z = vec2((head.w + lo.y) % size, (head.w + lo.y + 1u) % size);
    var words: array<u32, 8>;
    for (var corner = 0u; corner < 8u; corner++) {
        let column = x[corner & 1u] + size * z[(corner >> 1u) & 1u];
        let height = select(y0, y1, (corner & 4u) != 0u);
        if light_cache.params.z > 0.0 && light_cache.head.x == 0u {
            let at_node = lo + vec2(corner & 1u, (corner >> 1u) & 1u);
            request_light(index, vec3(at_node.x % size, height, at_node.y % size));
        }
        words[corner] = head.y + LIGHT_CACHE_NODE_WORDS * (column + size * size * height);
    }
    return cloud_light_cache_filter(words, vec3(fract(node.x), y - f32(y0), fract(node.y)));
}

// A coarse level's brick: one page-table entry, then where its light is
// ready one filtered read of the slot's node brick. Returns the level's share
// as the density read gives it: positive with light, negative where the
// level holds clear air there (an empty entry or above its bricks), which
// covers its share without light, and zero where it holds nothing.
fn cloud_light_cache_coarse_read(index: u32, level: WeatherVolumeLevel, point: vec3<f32>,
                                 value: ptr<function, array<vec4<f32>, 2>>) -> f32 {
    let side = level.atlas.y;
    let layers = level.atlas.z;
    let p = (point.xz - level.metres.xy) / level.metres.z;
    let extent = f32(side) * WEATHER_BRICK;
    let edge = min(min(p.x, p.y), extent - max(p.x, p.y));
    if edge <= 0.0 { return 0.0; }
    let s = clamp(edge / level.shape.z, 0.0, 1.0);
    let share = s * s * (3.0 - 2.0 * s);
    let y = (point.y - level.metres.w) / level.shape.x;
    if y < 0.0 || y >= f32(layers) * WEATHER_BRICK { return -share; }
    let node = vec3(p.x, y, p.y);
    let brick = min(vec3<u32>(node / WEATHER_BRICK), vec3(side - 1u, layers - 1u, side - 1u));
    let entry = weather_page(level.atlas.x + brick.x + side * (brick.z + side * brick.y));
    if entry == 0u { return -share; }
    if entry == WEATHER_MISSING { return 0.0; }
    let slot = entry - 1u;
    if !cloud_light_cache_ready(slot) { return 0.0; }
    // The cache's nodes sit at every second density node of the brick.
    let local = clamp(node - vec3<f32>(brick) * WEATHER_BRICK, vec3(0.0), vec3(WEATHER_BRICK)) * 0.5;
    let lo = min(vec3<u32>(local), vec3(LIGHT_CACHE_BRICK_NODES - 2u));
    let f = local - vec3<f32>(lo);
    let n = LIGHT_CACHE_BRICK_NODES;
    let base = light_cache.head.w + slot * n * n * n * LIGHT_CACHE_NODE_WORDS;
    var words: array<u32, 8>;
    for (var corner = 0u; corner < 8u; corner++) {
        let at = lo + vec3(corner & 1u, (corner >> 2u) & 1u, (corner >> 1u) & 1u);
        if light_cache.params.z > 0.0 && light_cache.head.x == 0u {
            request_light(index, brick * n + at);
        }
        words[corner] = base + LIGHT_CACHE_NODE_WORDS * (at.x + n * (at.z + n * at.y));
    }
    *value = cloud_light_cache_filter(words, f);
    return share;
}

// One filtered cache read at each level the sample blends, at most two.
// Where the cache holds no node the share passes to the next coarser level,
// and where none holds it the sample takes the Sun path alone.
fn cloud_light_cache_read(point: vec3<f32>, distance: f32) -> CloudLightCacheSample {
    let volume_point = point + vec3(cloud.volume.x, 0.0, cloud.volume.y);
    var sum = array(vec4(0.0), vec4(0.0));
    // The share the levels cover, as the density read blends them, and the
    // part of it that holds light. Clear air covers without light: the
    // sample's density, and so its light, comes from the other levels.
    var covered = 0.0;
    var lit = 0.0;
    var reads = 0u;
    for (var index = 0u; index < weather_volume.grid.w && reads < 2u && covered < 0.999; index++) {
        let level = weather_volume.levels[index];
        var value = array(vec4(0.0), vec4(0.0));
        var share = 0.0;
        if level.shape.y > 0.5 {
            if light_cache.levels[2u * index].x != 3u { continue; }
            share = cloud_light_cache_coarse_read(index, level, volume_point, &value);
        } else {
            let at = cloud_light_cache_fine(index, level, volume_point);
            if at.w > 0.0 {
                value = cloud_light_cache_fine_read(index, at.xyz);
                share = at.w;
            }
        }
        if share < 0.0 {
            covered += -share * (1.0 - covered);
            continue;
        }
        let w = share * (1.0 - covered);
        if w <= 0.0 { continue; }
        sum[0] += w * value[0];
        sum[1] += w * value[1];
        lit += w;
        covered += w;
        reads += 1u;
    }
    if (lit <= 0.0 || covered < 0.5) && distance < 65000.0 {
        // At deck heights the density path is procedural and never reads the
        // volume, so a sample there outside every resident brick has no voxel
        // by construction; it is counted apart from the fallbacks.
        if lit <= 0.0 && weather_may_have_deck(point.y, cloud.bank_noise.w) {
            atomicAdd(&light_cache.counters[1], 1u);
        } else {
            atomicAdd(&light_cache.counters[0], 1u);
        }
    }
    if lit <= 0.0 { return cloud_light_cache_none(); }
    let a = sum[0] / lit;
    let b = sum[1] / lit;
    let scale = 2.0 * light_cache.params.x;
    return CloudLightCacheSample(vec2(a.x, b.x * LIGHT_CACHE_SEGMENT), vec2(a.y, a.w),
        vec3(b.y, b.z * scale, b.w * scale), a.z, covered);
}

// The daylight source's local light from the cache: one Sun-path read where
// the cached segment ends. A partial cache weight blends toward the Sun path.
// Where the low-Sun path already read the Sun path for this sample (`shared_sun`
// not negative), its Sun depth stands in, so the sample reads it once.
fn cloud_daylight_cached(world: vec3<f32>, cache: CloudLightCacheSample, distance: f32,
                         transmission: f32, shared_sun: f32) -> CloudDaylightLight {
    let local = cloud_daylight_local(distance, transmission) * cache.weight;
    if shared_sun >= 0.0 {
        return CloudDaylightLight(shared_sun, local, cache.probes);
    }
    let endpoint = world + mapping.path_border.xyz * (local * cache.day.y);
    return CloudDaylightLight(local * cache.day.x + cloud_sun_depths(endpoint, endpoint.y).x,
        local, cache.probes);
}

// The low-Sun path from the cache: its front over the chord the view weight
// keeps, then one read of the Sun path, offset by the cached key-plane filter.
fn cloud_valley_low_cached(world: vec3<f32>, point: vec3<f32>, cache: CloudLightCacheSample,
                           distance: f32, twilight: f32, refine: f32) -> vec2<f32> {
    let local = cloud_valley_low_local(distance, refine) * cache.weight;
    let reach = local * cloud_valley_low_reach(point, twilight);
    let tail = cloud_sun_depths(world + mapping.path_border.xyz * reach, world.y);
    let toward = local * cache.low.x + max(0.0, tail.x + twilight * refine * cache.low.y);
    return vec2(toward, toward + max(0.0, tail.y - tail.z));
}

fn cloud_valley_low_cached_light(cache: CloudLightCacheSample, distance: f32,
                                 transmission: f32) -> CloudLowLight {
    let weight = cloud_valley_low_relief(distance, transmission) * cache.weight;
    return CloudLowLight(weight, cache.probes, cache.sky_far);
}

// Run the tap code at one cache node. The footprint is the view's at the
// node's distance, as the taps it stands in for would use.
fn cloud_light_cache_fill_node(volume_point: vec3<f32>, word: u32) {
    let point = volume_point - vec3(cloud.volume.x, 0.0, cloud.volume.y);
    let drift = vec3(cloud.drift.x, 0.0, cloud.drift.y);
    let camera = atmosphere.camera_altitude.xyz - drift + vec3(cloud.volume.x, 0.0, cloud.volume.y);
    let footprint = max(21.0, light_cache.params.y * distance(volume_point, camera));
    let world = point + drift;
    let path = mapping.path_border.xyz;
    let daylight = smoothstep(0.38, 0.65, path.y);
    let low_sun = 1.0 - smoothstep(0.36, 0.62, atmosphere.sun_lux.y);
    let twilight = 1.0 - smoothstep(0.045, 0.22, atmosphere.sun_lux.y);
    var day = vec2(0.0);
    var low = vec2(0.0);
    if daylight > 0.0 {
        day = cloud_daylight_sun_taps(point, footprint, LIGHT_CACHE_SEGMENT);
    }
    if daylight < 1.0 && path.y > 0.0 {
        let reach = cloud_valley_low_reach(point, twilight);
        low.x = cloud_valley_low_front(point, footprint, reach);
        if twilight > 0.0 {
            // The key-plane filter's offset from the unfiltered tail, per unit
            // of the sample's filter weight.
            let end = world + path * reach;
            let centre = cloud_sun_depths(end, world.y).x;
            let filtered = cloud_valley_low_tail(world, end, footprint, twilight).x;
            low.y = (filtered - centre) / twilight;
        }
    }
    let probes = cloud_sky_probes(point, footprint, mix(0.35, 0.38, low_sun));
    var sky_far = 0.0;
    if low_sun > 0.0 {
        sky_far = cloud_plume_sky_far(point, footprint, twilight);
    }
    let scale = 1.0 / (2.0 * light_cache.params.x);
    light_cache.words[word] = pack2x16float(vec2(day.x, low.x));
    light_cache.words[word + 1u] = pack2x16float(vec2(sky_far, low.y));
    light_cache.words[word + 2u] = pack4x8unorm(vec4(day.y / LIGHT_CACHE_SEGMENT, probes.x,
        probes.y * scale, probes.z * scale));
}

// One job a workgroup: a fine level's column of heights, or a coarse slot's
// node brick. Jobs follow the header's fixed words.
// Re-resolve the coordinates through this frame's mappings. A moved
// window may make the request less useful, never a write to a stale slot.
fn refresh_visible_light(bucket: u32) {
    if bucket == 0u { return; }
    let key = atomicExchange(&light_cache.requests[bucket], 0u);
    if key == 0u { return; }
    let index = (key >> 27u) - 1u;
    let at = vec3(key, key >> 18u, key >> 9u) & vec3(511u);
    let level = weather_volume.levels[index];
    let head = light_cache.levels[2u * index];
    var node: vec3<f32>;
    var word: u32;
    if head.x == 3u {
        let n = LIGHT_CACHE_BRICK_NODES;
        let brick = at / n;
        let side = level.atlas.y;
        let entry = weather_page(level.atlas.x + brick.x + side * (brick.z + side * brick.y));
        if entry == 0u || entry == WEATHER_MISSING { return; }
        let slot = entry - 1u;
        if !cloud_light_cache_ready(slot) { return; }
        let local = at % n;
        node = vec3<f32>(brick * u32(WEATHER_BRICK) + 2u * local);
        word = light_cache.head.w + LIGHT_CACHE_NODE_WORDS *
            (slot * n * n * n + local.x + n * (local.z + n * local.y));
    } else if head.x == 1u {
        let shape = light_cache.levels[2u * index + 1u];
        let size = shape.w;
        let column = (head.z + at.x) % size + size * ((head.w + at.z) % size);
        node = vec3<f32>(at) + 0.5;
        word = head.y + LIGHT_CACHE_NODE_WORDS * (column + size * size * at.y);
    } else { return; }
    let point = vec3(level.metres.x + node.x * level.metres.z, level.metres.w + node.y * level.shape.x,
        level.metres.y + node.z * level.metres.z);
    cloud_light_cache_fill_node(point, word);
    atomicAdd(&light_cache.counters[2], 1u);
    let count = atomicAdd(&light_cache.requests[0], 1u) + 1u;
    atomicMax(&light_cache.counters[3], count);
}

@compute @workgroup_size(128)
fn fill_light_cache(@builtin(workgroup_id) group: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32) {
    let job_index = group.x + groups.x * group.y;
    if groups.y == 2u {
        refresh_visible_light(128u * job_index + lane);
        return;
    }
    if job_index >= light_cache.head.y { return; }
    let job = vec4(light_cache.words[4u * job_index], light_cache.words[4u * job_index + 1u],
        light_cache.words[4u * job_index + 2u], light_cache.words[4u * job_index + 3u]);
    let index = job.x & 255u;
    let level = weather_volume.levels[index];
    if level.shape.y > 0.5 {
        let n = LIGHT_CACHE_BRICK_NODES;
        if lane >= n * n * n { return; }
        let node = vec3(lane % n, lane / (n * n), (lane / n) % n);
        let brick = vec3(job.z, job.x >> 8u, job.w);
        let at = vec3<f32>(brick * u32(WEATHER_BRICK) + 2u * node);
        let point = vec3(level.metres.x + at.x * level.metres.z, level.metres.w + at.y * level.shape.x,
            level.metres.y + at.z * level.metres.z);
        let word = light_cache.head.w + LIGHT_CACHE_NODE_WORDS * (job.y * n * n * n + lane);
        cloud_light_cache_fill_node(point, word);
        return;
    }
    let head = light_cache.levels[2u * index];
    let shape = light_cache.levels[2u * index + 1u];
    if lane >= shape.z { return; }
    // Cache-window columns; the level's window is shifted from it.
    let columns = vec2<f32>(vec2(job.y, job.z)) - vec2<f32>(bitcast<vec2<i32>>(shape.xy)) + 0.5;
    let point = vec3(level.metres.x + columns.x * level.metres.z,
        level.metres.w + (f32(lane) + 0.5) * level.shape.x,
        level.metres.y + columns.y * level.metres.z);
    let size = shape.w;
    let column = (head.z + job.y) % size + size * ((head.w + job.z) % size);
    cloud_light_cache_fill_node(point, head.y + LIGHT_CACHE_NODE_WORDS * (column + size * size * lane));
}
