fn film_rings(ground: vec3<f32>, normal: vec3<f32>, footprint: f32) -> vec2<f32> {
    let rain = rain_settings();
    if rain.grid.w == 0.0 { return vec2(0.0); }
    let local = rain_local(rain, ground.xz);
    var contact = vec2(0.0);
    if local.z > 0.0 {
        let mip = log2(max(1.0, footprint * 512.0 / (1.28 * max(normal.y, 0.25))));
        contact = local.z * textureSampleLevel(cascades, rain_periodic, local.xy,
            i32(RAIN_FIRST_LAYER + 4u), mip).yz;
    }
    let exposure = rain_shares(rain, ground.xz, ground.y).x;
    if exposure <= 0.0 { return contact; }
    var slope = vec2(0.0);
    for (var band = 0u; band < 2u; band += 1u) {
        let side = rain.lengths[band];
        let metres = footprint * rain.footprint_scale[band] / max(normal.y, 0.25);
        let mip = max(0.0, log2(metres / (side / 512.0)));
        let layer = i32(RAIN_FIRST_LAYER + 2u * band);
        slope += textureSampleLevel(cascades, rain_periodic, ground.xz / side, layer, mip).yz;
    }
    return contact + slope * exposure * 0.16;
}
