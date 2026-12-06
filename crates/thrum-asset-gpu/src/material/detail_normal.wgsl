// Only the explicit detail entry points call these functions. An unbound
// neighbour still exits before every sample.
// The three charts are anchored at the same world origin, not at a tile's placement origin.
// Both side charts keep world Y as V so steep walls do not stretch their strata.
fn cooked_detail_chart(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, layer: i32) -> vec2<f32> {
    // When the footprint resolves barely one period, fade out the remaining normal variation
    // smoothly. The sampler handles the finer texel-scale footprint with mips and anisotropy.
    let footprint = max(dot(dx, dx), dot(dy, dy));
    let retained = 1.0 - smoothstep(0.0625, 0.5625, footprint);
    if retained <= 0.0 { return vec2(0.0); }
    let encoded = textureSampleGrad(normal_textures, material_sampler, uv, layer, dx, dy).rg;
    // The source is linear RGB. Subtract the exact 8-bit flat code, not 0.5. Filtering the
    // signed XY perturbation instead of renormalizing the texel preserves mip cancellation.
    return (encoded - vec2(128.0 / 255.0)) * (retained * (255.0 / 127.0));
}

fn cooked_detail_normal(input: VertexOutput, material: MaterialRecord, n: vec3<f32>) -> vec3<f32> {
    // Take derivatives in uniform control flow, before either the placement or chart branches.
    let dx_m = dpdx(input.world_position);
    let dy_m = dpdy(input.world_position);
    let repeat_m = bitcast<f32>(material.flags.y);
    if repeat_m <= 0.0 { return n; }

    let p = input.world_position / repeat_m;
    // Once a repeat is smaller than the coordinate's representable spacing, no chart can
    // resolve its phase. This also keeps extreme authored scales away from texture sampling.
    if any(abs(p) >= vec3(16777216.0)) { return n; }
    let dx = dx_m / repeat_m;
    let dy = dy_m / repeat_m;
    let s = select(vec3(-1.0), vec3(1.0), n >= vec3(0.0));
    // Sharper slopes favour the best-conditioned chart without a hard change at a tie.
    let squares = n * n;
    let weights = squares * squares;
    let layer = i32(material.texture_layers.y);
    var perturbation = vec3(0.0);
    if weights.x > 0.0 {
        let chart = vec2(-s.x, 1.0);
        let d = cooked_detail_chart(p.zy * chart, dx.zy * chart, dy.zy * chart, layer);
        perturbation += weights.x * vec3(0.0, d.y, -s.x * d.x);
    }
    if weights.y > 0.0 {
        let chart = vec2(1.0, -s.y);
        let d = cooked_detail_chart(p.xz * chart, dx.xz * chart, dy.xz * chart, layer);
        perturbation += weights.y * vec3(d.x, 0.0, -s.y * d.y);
    }
    if weights.z > 0.0 {
        let chart = vec2(s.z, 1.0);
        let d = cooked_detail_chart(p.xy * chart, dx.xy * chart, dy.xy * chart, layer);
        perturbation += weights.z * vec3(s.z * d.x, d.y, 0.0);
    }
    // Project the blended perturbation onto the mesh tangent plane. A flat chart adds zero
    // even at ties and cannot bend a slope toward a projection axis.
    if all(perturbation == vec3(0.0)) { return n; }
    let tangent = (perturbation - n * dot(perturbation, n)) / dot(weights, vec3(1.0));
    let shading = n + material.surface.w * tangent;
    let length2 = dot(shading, shading);
    if length2 > 1e-8 && length2 < 1e30 { return shading * inverseSqrt(length2); }
    return n;
}

fn shade_cooked_detail(input: VertexOutput, receiver: ShadowReceiver,
                       front_facing: bool, shadowed: bool) -> vec4<f32> {
    let material = read_surface_material(input);
    let shading_normal = cooked_detail_normal(input, material, normalize(input.normal));
    return shade_material(input, receiver, front_facing, shadowed, material, shading_normal);
}
