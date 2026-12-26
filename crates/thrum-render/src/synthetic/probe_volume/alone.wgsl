// One invocation reads all eight probes round its place.

fn probe_irradiance(world_position: vec3<f32>, normal: vec3<f32>, seen_from: vec3<f32>, fallback_sky: vec3<f32>) -> vec3<f32> {
    return probe_irradiance_by(false, world_position, normal, seen_from, fallback_sky);
}

// The first probe to read, and how many further on each next one is.
fn probe_share(together: bool) -> vec2<u32> {
    return vec2<u32>(0u, 1u);
}

fn probe_whole(together: bool, part: vec4<f32>) -> vec4<f32> {
    return part;
}

fn probe_any(together: bool, says: bool) -> bool {
    return says;
}
