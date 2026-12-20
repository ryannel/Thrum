fn mirror_clip_uv(clip: vec4<f32>) -> vec2<f32> {
    if clip.w <= 0.0 { return vec2(-1.0); }
    return clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
}

fn mirror_uv(record: SecondaryViewRecord, point: vec3<f32>) -> vec2<f32> {
    return mirror_clip_uv(record.view_proj * vec4(point, 1.0));
}

// The same projected endpoint sets the address and its angular
// derivatives. A direction has no parallax and has unit derivative
// scale. A finite hit scales both by the length along the ray.
struct MirrorProjection {
    clip: vec4<f32>,
    along: f32,
}

fn mirror_reproject(
    record: SecondaryViewRecord, world: vec3<f32>, ray: vec3<f32>, pixel: vec2<i32>, depth: f32,
) -> MirrorProjection {
    if depth == 0.0 {
        return MirrorProjection(record.view_proj * vec4(ray, 0.0), 1.0);
    }
    let center = (vec2<f32>(pixel) + 0.5) / record.extent.xy;
    let clip = vec4(center * vec2(2.0, -2.0) + vec2(-1.0, 1.0), depth, 1.0);
    let scenery = record.inverse_view_proj * clip;
    let along = max(dot(scenery.xyz / scenery.w - world, ray), 0.0);
    return MirrorProjection(record.view_proj * vec4(world + ray * along, 1.0), along);
}

fn mirror_texel(uv: vec2<f32>, extent: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(uv * extent);
}
