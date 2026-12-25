// A sky that goes on below the horizon, for a scene that hangs in the air. Each direction below sees
// the air that its mirror image above sees, with the glow round the Sun where the Sun is and not a
// second time below. Seen steeply it is thicker than the air overhead, so it pales toward the depth
// as haze does, and at the horizon it is the same as the air above. The light of a low Sun does not
// reach down there, so toward dusk the depth is darker than the sky.
fn open_mu(mu: f32) -> f32 {
    let mirrored=2.0*atmosphere.sky_mapping.y-asin(clamp(mu,-1.0,1.0));
    return sin(min(mirrored,0.5*PI));
}
// How much of what a direction below sees is the ground: all of it, none in an open sky, and in one with
// a floor of cloud more with each degree under the horizon, where haze hides the floor's edge.
fn ground_share(below: bool, mu: f32) -> f32 {
    if !below || atmosphere.ground.w>=0.0 { return 1.0; }
    if all(atmosphere.ground.rgb==vec3(0.0)) { return 0.0; }
    return smoothstep(0.0,FLOOR_HAZE,open_mu(mu)-atmosphere.sky_mapping.x);
}
fn open_sky(h: f32, seen: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let ray=open_transport(h,seen,sun);
    return project_spectrum(ray.lo.radiance,ray.hi.radiance)*SKY_LUT_GAIN;
}
fn open_transport(h: f32, seen: vec3<f32>, sun: vec3<f32>) -> SpectralRay {
    let up=open_mu(seen.y);
    let across=length(seen.xz);
    let direction=vec3(seen.xz*(sqrt(max(0.0,1.0-up*up))/max(across,1e-6)),up).xzy;
    let distance=top_distance(h,up);
    let thickness=1.0+OPEN_SKY_THICKNESS*max(0.0,up);
    let phase=medium_phase(dot(seen,sun));
    var ray=empty_ray();
    for(var step=0u;step<48u;step++) {
        let a=f32(step)/48.0;
        let b=f32(step+1u)/48.0;
        let t=0.5*(a*a+b*b)*distance;
        let p=vec3(0.0,h,0.0)+direction*t;
        let ah=altitude(p);
        let mu=local_sun_mu(p,sun);
        let direct=spectral_sun_pair(ah,mu,transmittance,lut_sampler);
        ray=lit_step(ray,medium_densities(ah),ah,mu,phase,(b*b-a*a)*distance*thickness,direct,multiple_scattering,lut_sampler);
    }
    let dusk=OPEN_SKY_DUSK*smoothstep(0.0,0.35,up)*(1.0-smoothstep(0.0,0.3,sun.y));
    ray.lo.radiance*=1.0-dusk;
    ray.hi.radiance*=1.0-dusk;
    return ray;
}
const OPEN_SKY_DUSK: f32 = 0.65;
const OPEN_SKY_THICKNESS: f32 = 2.0;
// The sine of the angle below the horizon at which a floor stands out of the haze: five degrees.
const FLOOR_HAZE: f32 = 0.09;
