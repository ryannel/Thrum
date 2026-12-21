// RAY-TRACING / LIGHTING WP2 (seam ruling 3):
// Hardware ray-batch provider. Traces a batch of RayBatchRequest records through
// `ray_hit_radiance_raw` (from hit_radiance.wgsl) and writes physical radiance,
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

struct RayBatchRequest {
    origin: vec3<f32>,
    reach: f32,
    direction: vec3<f32>,
    flags: u32,
}

struct RayBatchResult {
    radiance: vec3<f32>,
    distance: f32,
    // 0 = miss, 1 = front face, 2 = back face
    hit_kind: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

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
    let dir = normalize(req.direction);
    let sample = ray_hit_radiance_raw(req.origin, dir, req.reach);
    if !sample.hit {
        // Miss: environment diffuse source for the ray's direction (converted to radiance by 1/pi
        // so hemisphere cosine integration * pi recovers environment_diffuse).
        let sky_rad = environment_diffuse(dir) * RAY_HIT_INV_PI;
        ray_batch_results[idx] = RayBatchResult(sky_rad, req.reach, 0u, 0u, 0u, 0u);
        return;
    }
    if !sample.front_face {
        ray_batch_results[idx] = RayBatchResult(vec3<f32>(0.0), sample.distance, 2u, 0u, 0u, 0u);
        return;
    }
    ray_batch_results[idx] = RayBatchResult(sample.radiance, sample.distance, 1u, 0u, 0u, 0u);
}
