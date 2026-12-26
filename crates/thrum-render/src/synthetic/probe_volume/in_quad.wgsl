// The four pixels of a quad read two of the eight probes each. Expects `forward/quad.wgsl`, and that
// `quad_surface` gave the place and the normal.

fn probe_irradiance(world_position: vec3<f32>, normal: vec3<f32>, seen_from: vec3<f32>, fallback_sky: vec3<f32>) -> vec3<f32> {
    if quad_shares {
        return probe_irradiance_by(true, world_position, normal, seen_from, fallback_sky);
    }
    return probe_irradiance_by(false, world_position, normal, seen_from, fallback_sky);
}

// The first probe to read, and how many further on each next one is.
fn probe_share(together: bool) -> vec2<u32> {
    if together {
        return vec2<u32>(quad_number(), 4u);
    }
    return vec2<u32>(0u, 1u);
}

fn probe_whole(together: bool, part: vec4<f32>) -> vec4<f32> {
    if together {
        return quad_sum(part);
    }
    return part;
}

fn probe_any(together: bool, says: bool) -> bool {
    if together {
        return quad_any(says);
    }
    return says;
}
