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
    // The luminance of what lamps and glowing things give, and of what has bounced before.
    lamps: f32,
    bounced: f32,
    // What the sky gives level ground at this moment, the same for every ray.
    sky: f32,
}
