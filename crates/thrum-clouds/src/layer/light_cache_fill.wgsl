// Run the tap code at one cache node. The footprint is the view's at the
// node's distance, as the taps it stands in for would use.
fn cloud_light_cache_fill_node(volume_point: vec3<f32>, word: u32) {
    cloud_billow_detail = WEATHER_SHARED_KEYS && (u32(cloud.volume.w) & 8u) == 0u;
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

// A node to fill: where it is in the volume and its first word, or no word.
struct CloudLightNode { point: vec3<f32>, word: u32 }
const NO_LIGHT_NODE: CloudLightNode = CloudLightNode(vec3(0.0), 0xffffffffu);

// Re-resolve the coordinates through this frame's mappings. A moved
// window may make the request less useful, never a write to a stale slot.
fn requested_light_node(bucket: u32) -> CloudLightNode {
    if bucket == 0u { return NO_LIGHT_NODE; }
    let key = atomicExchange(&light_cache.requests[bucket], 0u);
    if key == 0u { return NO_LIGHT_NODE; }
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
        if entry == 0u || entry == WEATHER_MISSING { return NO_LIGHT_NODE; }
        let slot = entry - 1u;
        if !cloud_light_cache_ready(slot) { return NO_LIGHT_NODE; }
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
    } else { return NO_LIGHT_NODE; }
    let point = vec3(level.metres.x + node.x * level.metres.z, level.metres.w + node.y * level.shape.x,
        level.metres.y + node.z * level.metres.z);
    atomicAdd(&light_cache.counters[2], 1u);
    let count = atomicAdd(&light_cache.requests[0], 1u) + 1u;
    atomicMax(&light_cache.counters[3], count);
    return CloudLightNode(point, word);
}

// One job a workgroup: a fine level's column of heights, or a coarse slot's
// node brick. Jobs follow the header's fixed words.
fn swept_light_node(job_index: u32, lane: u32) -> CloudLightNode {
    if job_index >= light_cache.head.y { return NO_LIGHT_NODE; }
    let job = vec4(light_cache.words[4u * job_index], light_cache.words[4u * job_index + 1u],
        light_cache.words[4u * job_index + 2u], light_cache.words[4u * job_index + 3u]);
    let index = job.x & 255u;
    let level = weather_volume.levels[index];
    if level.shape.y > 0.5 {
        let n = LIGHT_CACHE_BRICK_NODES;
        if lane >= n * n * n { return NO_LIGHT_NODE; }
        let node = vec3(lane % n, lane / (n * n), (lane / n) % n);
        let brick = vec3(job.z, job.x >> 8u, job.w);
        let at = vec3<f32>(brick * u32(WEATHER_BRICK) + 2u * node);
        let point = vec3(level.metres.x + at.x * level.metres.z, level.metres.w + at.y * level.shape.x,
            level.metres.y + at.z * level.metres.z);
        return CloudLightNode(point,
            light_cache.head.w + LIGHT_CACHE_NODE_WORDS * (job.y * n * n * n + lane));
    }
    let head = light_cache.levels[2u * index];
    let shape = light_cache.levels[2u * index + 1u];
    if lane >= shape.z { return NO_LIGHT_NODE; }
    // Cache-window columns; the level's window is shifted from it.
    let columns = vec2<f32>(vec2(job.y, job.z)) - vec2<f32>(bitcast<vec2<i32>>(shape.xy)) + 0.5;
    let point = vec3(level.metres.x + columns.x * level.metres.z,
        level.metres.w + (f32(lane) + 0.5) * level.shape.x,
        level.metres.y + columns.y * level.metres.z);
    let size = shape.w;
    let column = (head.z + job.y) % size + size * ((head.w + job.z) % size);
    return CloudLightNode(point, head.y + LIGHT_CACHE_NODE_WORDS * (column + size * size * lane));
}

@compute @workgroup_size(128)
fn fill_light_cache(@builtin(workgroup_id) group: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32) {
    let job_index = group.x + groups.x * group.y;
    var node: CloudLightNode;
    if groups.y == 2u {
        // A sparse refresh takes a part of the mailboxes a frame, in turn. The
        // hash moves a node between them, so every seen node has its turn.
        let part = u32(light_cache.params.w) * groups.x * 2u;
        node = requested_light_node(128u * (part + job_index) + lane);
    } else {
        node = swept_light_node(job_index, lane);
    }
    // One call: the compiler copies the taps out at each.
    if node.word != NO_LIGHT_NODE.word { cloud_light_cache_fill_node(node.point, node.word); }
}
