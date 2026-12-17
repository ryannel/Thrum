// Solar scattering per unit beam irradiance. The primary lobe sees
// the full extinction. A second, broader lobe carries the rest of the
// delta-scaled beam. Its mean cosine is that of two deflections.
const WATER_G=0.955*0.90+0.045*(-0.20);
const ICE_G=0.75;
const BEAM_RATE=0.15;

fn phase_hg(g:f32, mu:f32) -> f32 {
    let v=max(0.001,1.0+g*g-2.0*g*mu);
    return 0.07957747*(1.0-g*g)*inverseSqrt(v*v*v);
}

fn liquid_lobes(mu:f32)->vec2<f32>{
    let single=0.955*phase_hg(0.90,mu)+0.045*phase_hg(-0.20,mu);
    return vec2(single,phase_hg(WATER_G*WATER_G,mu));
}

fn ice_lobes(mu:f32)->vec2<f32>{
    return vec2(phase_hg(ICE_G,mu),phase_hg(ICE_G*ICE_G,mu));
}

fn solar_beam(path:f32, g:f32, lobes:vec2<f32>)->f32{
    let direct=pow(path,1.0/BEAM_RATE);
    let forward=pow(path,(1.0-g*g)/BEAM_RATE);
    return direct*lobes.x+(forward-direct)*lobes.y;
}

// Conservative two-stream solution with delta scaling. The distances
// toward and away from the Sun are optical depths along its ray.
// U and D are hemispheric diffuse fluxes divided by the intercepted
// beam power. No diffuse light enters through either boundary.
fn diffuse_slab(toward:f32, away:f32, incidence:f32, g:f32)->f32{
    let span=toward+away;
    let rate=1.0-g*g;
    let k=0.75*(1.0-g)*incidence;
    let beam=exp(-rate*toward);
    let end=exp(-rate*span);
    let beta=0.5-0.75*incidence;
    let trans=(1.0-beta*(1.0-end))/(1.0+k*span);
    let up=trans*k*away+beta*(beam-end);
    let down=up+trans-beam;
    // Keep a scalar source in the volume. Take the linear angular
    // moment in the escaping hemisphere at mean cosine 2/3.
    let emitted=0.5*(up+down+g*abs(up-down));
    return max(0.0,emitted)*incidence*0.31830989;
}

// In a level layer the top boundary is h*toward away. If the vertical
// ray escapes sooner, only the fraction that would reach that depth
// by diffusion contributes. Extrapolate the free boundary by 2/3 of
// a transport mean free path. A level layer gets exactly one.
fn solar_diffuse(toward:f32, away:f32, above:f32, h:f32, heap:bool, g:f32)->f32{
    let depth=(1.0-g)*toward;
    let boundary=2.0/3.0;
    let escape=min(1.0,(boundary+(1.0-g)*above)/(boundary+h*depth));
    // The top and the Sun-facing flank share the projected area of
    // a heap. After multiple deflections the flank is out of sight.
    let memory=select(1.0,exp(-depth),heap);
    let m=select(h,mix(h,sqrt(0.5+0.5*h),memory),heap);
    return escape*diffuse_slab(toward,away*memory,m,g);
}
