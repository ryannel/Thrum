fn scattering_step(
    densities: vec3<f32>, phase: vec2<f32>, dt: f32, bank: u32,
    direct: vec4<f32>, multiple: vec4<f32>,
) -> Segment {
    let rayleigh=RAYLEIGH_BETA[bank]*densities.x;
    let mie=aerosol.scattering[bank]*densities.y;
    let single=(rayleigh*phase.x+mie*phase.y)*direct;
    return integrate_segment(single+(rayleigh+mie)*multiple,extinction(densities,bank),dt);
}
// `scattering_phase` with the air's own mean scattering cosine. That one stays literal: a parameter
// moves the last bit of the fixed air.
fn medium_phase(cosine: f32) -> vec2<f32> {
    let g=aerosol.asymmetry.x;
    let mie=(1.0-g*g)/(4.0*PI*pow(max(0.001,1.0+g*g-2.0*g*cosine),1.5));
    return vec2(scattering_phase(cosine).x,mie);
}
