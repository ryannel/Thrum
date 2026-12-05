// The terrain horizon and the distant cascade approximate the same blockers at
// different raster resolutions. At the overlap a coarse height texel subtends
// more than the Sun's disk. Include its positional uncertainty in both distant
// filters, or the narrower of the two answers cuts the other's transition off.
// This is filter support, not a change to the emitter or sky disk.
fn terrain_shadow_aperture() -> f32 {
    let low_sun = 1.0 - smoothstep(0.075, LOW_SUN_SINE, light.direction_to_light.y);
    let texel_angle = 0.5 * shadows.horizon.w / max(shadows.profile.z, 1.0);
    return 1.0 + low_sun * min(2.0, texel_angle / SUN_TAN_RADIUS);
}

// Keep the ordinary contact band. Ease into the wider support as the
// unexpanded disk stops fitting the local map's search footprint.
fn distant_terrain_footprint(radius: f32) -> f32 {
    let far = smoothstep(SUN_SEARCH_TEXELS, 2.0 * SUN_SEARCH_TEXELS, radius);
    return radius * mix(1.0, terrain_shadow_aperture(), far);
}
