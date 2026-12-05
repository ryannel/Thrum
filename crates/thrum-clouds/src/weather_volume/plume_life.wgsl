// Match the CPU plume column. Apply to each height endpoint before blending
// the layer, so a column and the volume are linear between the same knots.
fn plume_crown_delay(local: vec2<f32>) -> f32 {
    return 0.13 * local.x - 0.08 * local.y - 0.14 * local.x * local.y;
}

fn plume_life(profile: f32, height: f32, age: f32, delay: f32) -> f32 {
    let updraft = height * (0.33 + delay);
    let growth = smoothstep(0.0, 0.16, age - updraft);
    let exposed = 1.0 - profile;
    let retreat = smoothstep(0.63, 1.0, age);
    return profile * growth * (1.0 - retreat * exposed * exposed);
}
