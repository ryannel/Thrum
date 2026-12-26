// Rays that the device's hardware traces, through the scene's acceleration structure.
//
// Expects `ray_hit_structure`, `ray_hit_records` and `ray_hit_normals`. Callers prepend
// `enable wgpu_ray_query;`.

struct RayHitRecord {
    color: vec3<f32>,
    normal_offset: u32,
    emission: vec3<f32>,
    // RAY_HIT_SHEET and RAY_HIT_LAMP, and from RAY_MOTION_SHIFT how it moves.
    flags: u32,
}

const RAY_HIT_NO_NORMALS: u32 = 0xffffffffu;
const RAY_HIT_SHEET: u32 = 1u;
const RAY_HIT_LAMP: u32 = 2u;

fn ray_hit_unpack_normal(packed: u32) -> vec3<f32> {
    let oct = unpack2x16snorm(packed);
    var n = vec3<f32>(oct.x, oct.y, 1.0 - abs(oct.x) - abs(oct.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

struct RayHitSurface {
    normal: vec3<f32>,
    front_face: bool,
}

fn ray_hit_surface(hit: RayIntersection, normal_offset: u32, ray_dir: vec3<f32>) -> RayHitSurface {
    var world_n = vec3<f32>(0.0, 1.0, 0.0);
    var front_face = hit.front_face;
    if normal_offset != RAY_HIT_NO_NORMALS {
        let local_n = ray_hit_unpack_normal(ray_hit_normals[normal_offset + hit.primitive_index]);
        // world_to_object holds M^{-1} in columns 0..3; vec * mat3x3 computes (M^{-1})^T * local_n.
        let inv_linear = mat3x3<f32>(
            hit.world_to_object[0],
            hit.world_to_object[1],
            hit.world_to_object[2],
        );
        let transformed = local_n * inv_linear;
        let len_sq = dot(transformed, transformed);
        if len_sq > 1e-20 {
            world_n = transformed * inverseSqrt(len_sq);
            front_face = dot(world_n, ray_dir) <= 0.0;
        }
    }
    if dot(world_n, ray_dir) > 0.0 {
        world_n = -world_n;
    }
    return RayHitSurface(world_n, front_face);
}

fn ray_first(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayMet {
    var query: ray_query;
    rayQueryInitialize(
        &query,
        ray_hit_structure,
        RayDesc(RAY_FLAG_FORCE_OPAQUE, RAY_HIT_REFLECTED_MASK, 0.0, reach, origin, direction),
    );
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        return RayMet(false, true, false, false, 0u, reach, vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let record = ray_hit_records[hit.instance_index];
    let surface = ray_hit_surface(hit, record.normal_offset, direction);
    let sheet = (record.flags & RAY_HIT_SHEET) != 0u;
    let lamp = (record.flags & RAY_HIT_LAMP) != 0u;
    return RayMet(true, surface.front_face, sheet, lamp, record.flags >> RAY_MOTION_SHIFT, hit.t, surface.normal,
        record.color, record.emission);
}

// Metal cannot assign a ray query again, so each ray has a call of its own.
fn ray_blocked(origin: vec3<f32>, toward: vec3<f32>, reach: f32) -> bool {
    var query: ray_query;
    let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT;
    rayQueryInitialize(
        &query,
        ray_hit_structure,
        RayDesc(flags, RAY_HIT_CAST_SHADOW_MASK, 0.0, reach, origin, toward),
    );
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query).kind != RAY_QUERY_INTERSECTION_NONE;
}
