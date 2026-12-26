// Traces a batch of RayBatchRequest records through `ray_hit_radiance_raw` (from
// hit_radiance.wgsl), whatever answers a ray on this device, and writes physical radiance,
// hit distance and front/back-face classification to RayBatchResult.
//
// Expects:
//   @group(0): EnvironmentProducts
//   @group(1): HitRadianceProducts (with ray_hit_indirect_irradiance supplied by caller)
//   @group(2): RayBatchConfig, RayBatchRequest[], RayBatchResult[]
//   @group(3): Optional indirect-light query bindings (e.g. probe volume)

struct RayBatchConfig {
    ray_count: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

const RAY_MISS_ROUGHNESS: f32 = 0.5;

@group(2) @binding(0) var<uniform> ray_batch_config: RayBatchConfig;
@group(2) @binding(1) var<storage, read> ray_batch_requests: array<RayBatchRequest>;
@group(2) @binding(2) var<storage, read_write> ray_batch_results: array<RayBatchResult>;

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= ray_batch_config.ray_count {
        return;
    }
    let req = ray_batch_requests[idx];
    if req.reach <= 0.0 {
        ray_batch_results[idx] = RayBatchResult(vec3<f32>(0.0), 0.0, 0u, 0.0, 0.0, 0.0);
        return;
    }
    let sky = dot(environment_diffuse(vec3<f32>(0.0, 1.0, 0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    let dir = normalize(req.direction);
    let sample = ray_hit_radiance_raw(req.origin, dir, req.reach, true);
    if !sample.hit {
        // Miss: the sky, or the land below its horizon, in the ray's own direction. The caller's
        // cosine integration then recovers environment_diffuse. A slightly blurred sky keeps a
        // few rays quiet.
        let sky_rad = environment_reflection(dir, RAY_MISS_ROUGHNESS, 1.0).light;
        ray_batch_results[idx] = RayBatchResult(sky_rad, req.reach, 0u, 0.0, 0.0, sky);
        return;
    }
    let motion = sample.motion << RAY_MET_MOTION_SHIFT;
    if !sample.front_face && !sample.sheet {
        ray_batch_results[idx] = RayBatchResult(vec3<f32>(0.0), sample.distance, 2u | motion, 0.0, 0.0, sky);
        return;
    }
    ray_batch_results[idx] = RayBatchResult(sample.radiance, sample.distance,
        select(3u, 1u, sample.front_face) | motion, sample.lamps, sample.bounced, sky);
}
