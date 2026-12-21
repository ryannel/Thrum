// Shared GPU-bound records for ray-batch requests and results (single declaration).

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
