fn mirror_hit(record: SecondaryViewRecord, depth_image: texture_2d_array<f32>, slot: i32, texel: vec2<i32>) -> vec4<f32> {
    let depth = mirror_load_depth(depth_image, texel, slot);
    let ndc = ((vec2<f32>(texel) + 0.5) / record.extent.xy) * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let hit = record.inverse_view_proj * vec4(ndc, depth, 1.0);
    return vec4(hit.xyz / hit.w, depth);
}

fn mirror_sharp(
    record: SecondaryViewRecord, colour: texture_2d_array<f32>, depth_image: texture_2d_array<f32>,
    linear: sampler, slot: i32, flat: vec3<f32>, pixel: vec2<f32>, depth: f32,
) -> vec4<f32> {
    let edge = record.extent.xy - 0.5;
    let size = record.extent.zw;
    let center = clamp(pixel, vec2(0.5), edge);
    let sharp = textureSampleLevel(colour, linear, center / size, slot, 0.0);
    let contact = 1.0 - smoothstep(1.25, 1.55, depth);
    if contact == 0.0 {
        return sharp;
    }

    // At a shallow contact a subpixel strip of the nearest bank may be absent
    // from the mirror raster, exposing lit terrain behind it. Recover the
    // bank from nearby samples just above the plane, within its local footprint.
    let sight = distance(flat, record.camera.xyz);
    let span = sight / record.extent.y;
    let grazing = abs(flat.y - record.camera.y) / max(sight, 0.05);
    // At low angles a single mirror texel spans metres along the plane.
    let radius = clamp(3.4 * span / max(0.025, grazing), 0.35, 9.0);
    let up = mirror_uv(record, flat + vec3(0.0, 0.25, 0.0)) * record.extent.xy - pixel;
    let projected = vec2<i32>(center);
    let up_step = up / max(max(abs(up.x), abs(up.y)), 0.0001);
    let neighbour = vec2<i32>(clamp(center + up_step, vec2(0.5), edge));
    let contact_texel = clamp(neighbour, projected - 1, projected + 1);
    // Both the bilinear footprint and the contact correction stay within
    // one texel of the projected ray. A farther bank is a different ray.
    for (var i = 0u; i < 2u; i++) {
        let candidate = select(projected, contact_texel, i == 1u);
        let hit = mirror_hit(record, depth_image, slot, candidate);
        let separation = distance(hit.xyz, flat);
        if hit.w > 0.0 && separation < radius && hit.y - flat.y < max(0.10, 7.0 * span) {
            let support = 1.0 - smoothstep(0.82 * radius, radius, separation);
            return mix(sharp, textureLoad(colour, candidate, slot, 0), contact * support);
        }
    }
    return sharp;
}
