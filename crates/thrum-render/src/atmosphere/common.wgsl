const SKY_ROWS: f32 = f32(SKY_ROW_COUNT);
const SKY_HALF_ROWS: u32 = SKY_ROW_COUNT / 2u;
const SKY_ZENITH_ROW: u32 = SKY_ROW_COUNT - 1u;
const SKY_HALF_INTERVALS: f32 = f32(SKY_HALF_ROWS - 1u);
const SKY_GROUND_EDGE: f32 = f32(SKY_HALF_ROWS) - 0.5;
const SKY_UPPER_EDGE: f32 = f32(SKY_HALF_ROWS) + 0.5;
// Fixed Earth profile, distances in metres, local +Y up at the camera.
@group(0) @binding(0) var<uniform> atmosphere: Atmosphere;
// LUT RGB is encoded only at storage boundaries; transport stays per unit Sun.
// For this unchanged M<0.05 closure, upward L<=3.582+0.05, so GroundE<=pi*3.632
// and rho=0.1 gives terminal L<=0.1/pi+0.1*3.632. Thus encoded GroundE<11685
// and full Sky<4125 fit fp16. A white scene ground reflects ten times that share: Sky<7770. These fixed-profile envelopes do not certify the
// isotropic multiple-scattering/ground-feedback approximation; recheck on change.
// Aerial RGB uses the same Sky gain: L<3.632 encodes below 3720. T stays unscaled.
const GROUND_MU_SAMPLES: u32 = 16u;
const GROUND_AZIMUTH_SAMPLES: u32 = 16u;
fn ground_sun_mu(entry: u32) -> f32 {
    if entry==0u { return -1.0; }
    if entry==GROUND_SUN_ENTRIES-1u { return 1.0; }
    let t=2.0*f32(entry)/f32(GROUND_SUN_ENTRIES-1u)-1.0;
    return sin(sign(t)*t*t*PI*0.5);
}
fn ground_irradiance_uv(mu: f32) -> vec2<f32> {
    let elevation=asin(clamp(mu,-1.0,1.0));
    let q=sign(elevation)*sqrt(abs(elevation)/(PI*0.5));
    let unit=(q+1.0)*0.5;
    return vec2((0.5+f32(GROUND_SUN_ENTRIES-1u)*unit)/f32(GROUND_SUN_ENTRIES),0.5);
}
// Uniform midpoint mu/azimuth quadrature on the upward horizontal hemisphere.
// The weight already contains cos(theta): sum weights=pi for constant radiance.
fn ground_hemisphere_sample(index: u32, mu_samples: u32, azimuth_samples: u32) -> vec4<f32> {
    let mu=(f32(index/azimuth_samples)+0.5)/f32(mu_samples);
    let phi=2.0*PI*(f32(index%azimuth_samples)+0.5)/f32(azimuth_samples);
    let radial=sqrt(max(0.0,1.0-mu*mu));
    return vec4(radial*cos(phi),mu,radial*sin(phi),mu*2.0*PI/f32(mu_samples*azimuth_samples));
}
fn scattering_phase(cosine: f32) -> vec2<f32> {
    return scattering_phase_toward(cosine,0.8);
}
// Molecular and aerosol phase; `g` is the aerosol's mean scattering cosine.
fn scattering_phase_toward(cosine: f32, g: f32) -> vec2<f32> {
    let rayleigh=3.0*(1.0+cosine*cosine)/(16.0*PI);
    let mie=(1.0-g*g)/(4.0*PI*pow(max(0.001,1.0+g*g-2.0*g*cosine),1.5));
    return vec2(rayleigh,mie);
}
fn local_sun_mu(p: vec3<f32>, sun: vec3<f32>) -> f32 {
    return dot(normalize(p+vec3(0.0,R,0.0)),sun);
}
fn ground_distance(h: f32, mu: f32) -> f32 {
    if !blocked(h,mu) { return -1.0; }
    let b = (R+h)*mu;
    let c = h*(2.0*R+h);
    return c/max(0.001,-b+sqrt(max(0.0,b*b-c)));
}
// Two disjoint angular-square halves. The rows on either side of the chart
// midpoint store distinct one-sided limits at the horizon. Lookups choose
// the sky side at exact tangency, and filtering stays within each half.
fn sun_azimuth(sun: vec3<f32>) -> f32 {
    if dot(sun.xz,sun.xz)<=1e-10 { return 0.0; }
    return atan2(sun.z,sun.x);
}
fn sky_angles(uv: vec2<f32>) -> vec2<f32> {
    let mapping=atmosphere.sky_mapping;
    var elevation: f32;
    if uv.y<0.5 {
        let q=clamp((SKY_GROUND_EDGE-uv.y*SKY_ROWS)/SKY_HALF_INTERVALS,0.0,1.0);
        elevation=mapping.y-mapping.w*q*q;
    } else {
        let q=clamp((uv.y*SKY_ROWS-SKY_UPPER_EDGE)/SKY_HALF_INTERVALS,0.0,1.0);
        elevation=mapping.y+mapping.z*q*q;
    }
    return vec2((uv.x*2.0-1.0)*PI,elevation);
}
