// The march attribution's arm (WP47.1), which only the view march sets: 1
// constant lighting, 2 also no erosion reads, 3 also no density reads, 4 the
// march skipped, 5 production with the formation bounds as empty-space
// traversal. Every other entry point leaves it at production.
var<private> cloud_march_arm: u32 = 0u;

// Whether the attribution arm removes the source the ladder lists `n`th.
fn cloud_march_removes(n: u32) -> bool {
    return RUNTIME_CHOICES && cloud_march_arm >= n && cloud_march_arm <= 4u;
}

// Whether heaped density comes from the weather volume at this height,
// which reads no detail noise.
fn cloud_volume_heaped(point: vec3<f32>) -> bool {
    return WEATHER_SHARED_KEYS && weather_volume.far_index.x != 0u
        && !weather_may_have_deck(point.y, cloud.bank_noise.w);
}

fn cloud_column(point: vec3<f32>, footprint: f32, detail: f32, full: bool) -> vec4<f32> {
    if cloud_volume_heaped(point) {
        let volume_point = point + vec3(cloud.volume.x, 0.0, cloud.volume.y);
        // A negative strength holds the thresholds at their means unread.
        let strength = select(cloud.volume.z, -cloud.volume.z, cloud_march_removes(2u));
        let heap = weather_heaped_lazy(point, volume_point, shape_noise, noise_sampler,
            cloud.puff_noise, strength, footprint, false, false);
        var far = 0.0;
        if heap.y < 1.0 && weather_formation_walk() {
            far = weather_far_heaped_lazy(point, volume_point, shape_noise, noise_sampler,
                cloud.puff_noise, strength, footprint, false, false);
        }
        return vec4(heap.x + far * (1.0 - heap.y), 0.0, 0.0, 0.0);
    }
    let uv = cloud_shape_uv(point);
    var thresholds = vec2(0.0);
    if WEATHER_SHARED_KEYS {
        thresholds = weather_thresholds(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, footprint, false, vec2(0.0, 1.0));
    } else {
        thresholds.x = weather_threshold(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, cloud.density_profile.x, full);
    }
    return procedural_density(point, footprint, cloud.weather, shape_noise, noise_sampler,
        uv, cloud.bank_noise, cloud.physical.y, detail, cloud.volume.xy, thresholds);
}

// Whether one sample finds no cloud in a stretch of a ray as wide as its footprint. A plume's skin
// is crumpled finer than that, so its density before erosion answers, which holds all of the skin.
fn cloud_leaves_clear(point: vec3<f32>, footprint: f32) -> bool {
    if !WEATHER_SHARED_KEYS {
        return cloud_column(point, footprint, cloud.density_profile.x, true).x == 0.0;
    }
    return procedural_density(point, footprint, cloud.weather, shape_noise, noise_sampler,
        cloud_shape_uv(point), cloud.bank_noise, 0.0, 0.0, cloud.volume.xy, vec2(0.0, 1.0)).x == 0.0;
}

fn cloud_coarse_column(point: vec3<f32>, footprint: f32) -> vec4<f32> {
    return cloud_column(point, footprint, cloud.density_profile.x, false);
}

fn cloud_light_column(point: vec3<f32>, footprint: f32) -> f32 {
    if cloud_volume_heaped(point) {
        let volume_point = point + vec3(cloud.volume.x, 0.0, cloud.volume.y);
        let heap = weather_heaped_lazy(point, volume_point, shape_noise, noise_sampler,
            cloud.puff_noise, cloud.volume.z, footprint, true, false);
        var far = 0.0;
        if heap.y < 1.0 && weather_formation_walk() {
            far = weather_far_heaped_lazy(point, volume_point, shape_noise, noise_sampler,
                cloud.puff_noise, cloud.volume.z, footprint, true, false);
        }
        return heap.x + far * (1.0 - heap.y);
    }
    let uv = cloud_shape_uv(point);
    var thresholds = vec2(0.0);
    if WEATHER_SHARED_KEYS {
        thresholds = weather_thresholds(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, footprint, true, vec2(0.0, 1.0));
    } else {
        thresholds.x = weather_threshold(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, cloud.density_profile.x, false);
    }
    return procedural_density(point, footprint, cloud.weather, shape_noise, noise_sampler,
        uv, cloud.bank_noise, cloud.physical.y, cloud.density_profile.x, cloud.volume.xy, thresholds).x;
}
