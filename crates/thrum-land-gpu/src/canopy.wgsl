// Light on a whole meadow, which far ground and far blades share.
struct GrassCanopy { colour: vec3<f32>, normal: vec3<f32>, occlusion: f32 }

// Sunlight goes some way into standing grass and comes back from its blades, more of it along the
// ground than straight up, and through them when the Sun is ahead. What that comes to is laid on a
// plain surface: a normal that leans to the Sun and a colour. The sky's light is not to change by
// it, so its share is taken out again.
fn grass_canopy(colour: vec3<f32>, slope: vec3<f32>, v: vec3<f32>, sun: vec3<f32>) -> GrassCanopy {
    let falls = max(dot(slope, sun), 0.0);
    let seen = max(dot(slope, v), 0.02);
    // Of light that is caught on its way in and again on its way out, this much is seen.
    let caught = falls / (1.22 * falls + 0.50 * seen + 0.01);
    let wanted = min(caught, 0.97);
    // Lean the normal toward the Sun until it is lit as much.
    var normal = slope;
    if wanted > falls && falls > 0.0 {
        let aside = normalize(slope - sun * falls + vec3(0.0, 1e-5, 0.0));
        normal = normalize(sun * wanted + aside * sqrt(1.0 - wanted * wanted));
    }
    if falls <= 0.0 { return GrassCanopy(colour, slope, 1.0); }
    // From the Sun's side no blade's shadow shows. From the other side light comes through.
    let ahead = saturate(0.5 - 0.5 * dot(v, sun));
    let lit = mix(1.0, 0.16, smoothstep(0.1, 0.7, ahead)) * caught / max(dot(normal, sun), 1e-3);
    let gain = 0.88 * lit + 1.7 * ahead * ahead * ahead * vec3(1.15, 1.10, 0.35);
    return GrassCanopy(colour * gain, normal, 0.8 / max(dot(gain, vec3(0.3, 0.6, 0.1)), 1.0));
}
