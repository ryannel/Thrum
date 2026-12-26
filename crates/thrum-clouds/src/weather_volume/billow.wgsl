// The skin of a plume, as `field/billow.rs` of the cloud model has it.

// A billow is a dome. The noise holds one minus the distance to its middle, which is a cone.
fn plume_domes(noise: vec3<f32>) -> vec3<f32> {
    let far = 0.85 - 0.68 * noise;
    return 1.0 - far * far;
}

const PLUME_DOME_LEAST: f32 = 1.0 - 0.85 * 0.85;
const PLUME_DOME_MOST: f32 = 1.0 - 0.17 * 0.17;

// How far the creases between billows raise the threshold, from the broad, middle and small domes.
fn plume_crease(domes: vec3<f32>) -> f32 {
    return clamp((1.0 - dot(PLUME_BILLOWS, domes) - PLUME_CREASE.x) / PLUME_CREASE.y, 0.0, 1.0);
}

// The share of the creases that is left at a height above the base.
fn plume_foot(height: f32) -> f32 {
    return mix(PLUME_FOOT.x, 1.0, smoothstep(0.0, PLUME_FOOT.y, height));
}

// How much of a plume's water has condensed at a height above the base.
fn plume_base_share(height: f32) -> f32 {
    return smoothstep(0.0, PLUME_BASE.x, height) * mix(PLUME_BASE.y, 1.0, smoothstep(0.0, PLUME_BASE.z, height));
}

// Density inside the skin, before the share that has condensed.
fn plume_solid(profile: f32, threshold: f32) -> f32 {
    return pow(clamp((min(profile, 1.0) - threshold) / PLUME_EDGE.x, 0.0, 1.0), PLUME_EDGE.y);
}
