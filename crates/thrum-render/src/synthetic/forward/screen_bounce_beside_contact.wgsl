// The bounce where the light step also reads the contact shade of the same gather. Both images hold the same
// surfaces, so what `ambient_contact` weighs each place by weighs the bounce as well. After a camera cut or a
// reset neither has an earlier frame, and the bounce is zero.
@group(1) @binding(34) var bounce_history: texture_2d<f32>;

// The light at the places `ambient_contact` has read, and the sum of their weights.
var<private> bounce_met: vec4<f32> = vec4<f32>(0.0);

fn contact_tap(at: vec2<i32>, weight: f32) {
    bounce_met += weight * vec4(textureLoad(bounce_history, at, 0).rgb, 1.0);
}

// Blocked directions answer with the blocker's own light: diffuse only, under
// the material's occlusion, and never part of the occlusion loss.
fn screen_bounce_light(input: VertexOutput, base: vec3<f32>, metalness: f32, ao: f32) -> vec3<f32> {
    if bounce_met.w <= 1e-4 { return vec3(0.0); }
    return base * (1.0 - metalness) * ao * max(bounce_met.rgb / bounce_met.w, vec3(0.0));
}
