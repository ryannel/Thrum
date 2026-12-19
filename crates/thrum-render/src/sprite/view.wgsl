// The 2D view uniform shared by the sprite pass and the light pass.
struct SpriteView {
    clip_per_world: vec2<f32>,
    centre_high: vec2<f32>,
    centre_low: vec2<f32>,
    alpha: f32,
    pixels_per_unit: f32,
}
