// The life of a heap, as `field/plume.rs` of the cloud model has it. A column's own delay lets the
// towers rise one after another. Apply `plume_life` to each height endpoint before blending the
// layer, so a column and the volume are linear between the same knots.
fn plume_crown_delay(local: vec2<f32>) -> f32 {
    return 0.13 * local.x - 0.08 * local.y - 0.14 * local.x * local.y;
}

// How much of its full height a column has reached.
fn plume_rise(age: f32, delay: f32) -> f32 {
    return mix(0.30, 1.0, smoothstep(0.02, 0.47, age - delay));
}

// An old heap thins from its edge inwards, and its top goes first.
fn plume_life(profile: f32, height: f32, age: f32, strength: f32) -> f32 {
    let old = smoothstep(0.62, 1.0, age);
    return max(0.0, profile * strength - old * 0.85 * (1.0 - 0.25 * (1.0 - height)));
}
