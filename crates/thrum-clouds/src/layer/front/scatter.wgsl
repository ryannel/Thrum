// Split the condensed water after computing its occupied fraction.
// A change of phase alone must never open a hole at the liquid edge.
// Return extinction relative to liquid, its ice share and the fraction
// of the convective source that still contributes liquid extinction.
fn mixed_extinction(height:f32, water:f32, anvil:f32, f:vec3<f32>,ratio:f32)->vec3<f32>{
    let frozen=smoothstep(0.0,1.0,f.x+f.y*clamp(height,0.0,f.z));
    let ice=ratio*frozen*water;
    let amount=max(anvil,water*(1.0-frozen)+ice);
    let crystals=max(anvil,ice);
    let liquid=max(0.0,amount-crystals)/max(1e-6,water);
    return vec3(amount,crystals/max(1e-6,amount),liquid);
}

// Solar scattering per unit beam irradiance. The primary lobe sees
// the full extinction. A second, broader lobe carries the rest of the
// delta-scaled beam. Its mean cosine is that of two deflections.
const WATER_G=0.955*0.90+0.045*(-0.20);
const ICE_G=0.75;
const BEAM_RATE=0.15;

// Store a mass-weighted ray in one unorm channel. A reciprocal retains
// unit sensitivity at the bright edge and a tail for rain in deep shade.
// The diffuse solution always receives the entire optical depth.
fn pack_beam(depth:f32, first:f32, resolve:bool)->f32{
    if resolve {return 1.0/(1.0+max(0.0,depth-first));}
    return exp(-BEAM_RATE*depth);
}

fn unpack_beam(value:f32, resolve:bool)->f32{
    if !resolve {return value;}
    return exp(BEAM_RATE*(1.0-1.0/max(1e-6,value)));
}

// Two-point Gauss-Radau with the local sample as the fixed endpoint.
// The second node lies two thirds of the way along the segment.
fn sun_node(span:f32)->f32{
    return (2.0/3.0)*span;
}

fn near_depth(span:f32, here:f32, next:f32)->f32{
    return span*(0.25*here+0.75*next);
}

fn phase_hg(g:f32, mu:f32) -> f32 {
    let v=max(0.001,1.0+g*g-2.0*g*mu);
    return 0.07957747*(1.0-g*g)*inverseSqrt(v*v*v);
}

fn liquid_lobes(mu:f32)->vec2<f32>{
    let single=0.955*phase_hg(0.90,mu)+0.045*phase_hg(-0.20,mu);
    return vec2(single,phase_hg(WATER_G*WATER_G,mu));
}

// The remaining non-diffracted energy travels through randomly
// oriented columns or scatters in the background distribution.
// See the side-face calculation in the cloud design for the fit.
fn cirrus_phase(mu:f32,columns:f32)->vec3<f32>{
    let background=vec3(phase_hg(0.50,mu));
    if columns<=0.0 {return background;}
    // Work in cosine space, with the same solid angle
    // per unit interval. The spread covers the aperture and Sun.
    let delta=vec3(0.9295532,0.9277376,0.9250914)-mu;
    let width=vec3(0.0078085,0.0064935,0.0054152);
    let decay=vec3(0.0317776,0.0322926,0.0330289);
    let gate=smoothstep(-width,width,delta);
    let sides=vec3(4.978277,4.908656,4.805730)*gate*exp(-max(-width,delta)/decay);
    return mix(background,sides,vec3(0.28859,0.28668,0.28391)*columns);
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
fn slab_flux(toward:f32, away:f32, incidence:f32, g:f32)->vec2<f32>{
    let span=toward+away;
    let rate=1.0-g*g;
    let k=0.75*(1.0-g)*incidence;
    let beam=exp(-rate*toward);
    let end=exp(-rate*span);
    let beta=0.5-0.75*incidence;
    let trans=(1.0-beta*(1.0-end))/(1.0+k*span);
    let up=trans*k*away+beta*(beam-end);
    let down=up+trans-beam;
    return vec2(up,down);
}

fn diffuse_slab(toward:f32, away:f32, incidence:f32, g:f32)->f32{
    let flux=slab_flux(toward,away,incidence,g);
    let up=flux.x;
    let down=flux.y;
    // Keep a scalar source in the volume. Take the linear angular
    // moment in the escaping hemisphere at mean cosine 2/3.
    let emitted=0.5*(up+down+g*abs(up-down));
    return max(0.0,emitted)*incidence*0.31830989;
}

// In a level layer the top boundary is h*toward away. If the vertical
// ray escapes sooner, only the fraction that would reach that depth
// by diffusion contributes. Extrapolate the free boundary by 2/3 of
// a transport mean free path. A level layer gets exactly one.
fn sky_escape(depth:f32, above:f32, h:f32, g:f32)->f32{
    let boundary=2.0/3.0;
    return min(1.0,(boundary+(1.0-g)*above)/(boundary+h*depth));
}

fn solar_diffuse(toward:f32, away:f32, above:f32, h:f32, heap:bool, g:f32)->f32{
    let depth=(1.0-g)*toward;
    let escape=sky_escape(depth,above,h,g);
    // The top and the Sun-facing flank share the projected area of
    // a heap. After multiple deflections the flank is out of sight.
    let memory=select(1.0,exp(-depth),heap);
    let m=select(h,mix(h,sqrt(0.5+0.5*h),memory),heap);
    return escape*diffuse_slab(toward,away*memory,m,g);
}

// A level layer intercepts h times the normal irradiance. Store that
// factor outside the unorm volume so dusk retains the noon precision.
// A heap can still see the Sun on its flank. Both have headroom above
// a Lambertian 1/pi. At night the level source itself is zero.
fn solar_span(h:f32, level:bool)->f32{
    return 0.5*select(1.0,max(1e-6,h),level);
}

// Keep the source linear in mass for trilinear filtering. Offset the
// unorm rounding threshold by a fixed fraction of a code per cell so
// adjacent columns of the same depth do not all step in one frame.
// The strides are 2^16 / r^i for i=1,2,3 and r^4=r+1, rounded.
fn store_diffuse(source:f32, water:f32, span:f32, cell:vec3<u32>)->f32{
    let code=dot(cell,vec3(53685u,43978u,36025u))&65535u;
    let offset=(f32(code)+0.5)/65536.0-0.5;
    return saturate((source/span)*water+offset/255.0);
}

// Two-stream response to a uniform sky over a black surface. For
// vertical optical depths u and d measure the two path resistances
// X = 1 + 1.5 (1-g) u, Y = 1 + 1.5 (1-g) d. The mean is Y/(X+Y)
// and the first moment adds 1.5 g mu/(X+Y) toward the sky.
// The complementary response is for the same light from below.
fn resistance(depth:f32,g:f32)->f32{
    return 1.0+1.5*(1.0-g)*depth;
}

fn sky_response(above:f32,below:f32,g:f32,mu:f32)->f32{
    return saturate((below+1.5*g*mu)/(above+below));
}

// The same layer cell can appear at many angles in a periodic field,
// or contain the eye. Keep the mean in that case. Estimate the nearer
// resistance at one mean free path along the escaping direction. Its
// share of the sum is min(mean,1-mean).
fn layer_response(mean:f32,g:f32,mu:f32)->f32{
    let inverse=min(mean,1.0-mean)/resistance(abs(mu),g);
    return saturate(mean+1.5*g*mu*inverse);
}

// Incoming light at the ground has a beam and a diffuse part. Only
// the former follows the direct shadow as the Sun sets.
fn ground_beam_share(beam:vec3<f32>,cosine:f32,projected:vec3<f32>)->vec3<f32>{
    let horizontal=max(vec3(0.0),beam)*max(0.0,cosine);
    let diffuse=max(vec3(0.0),projected)*3.14159265;
    return horizontal/max(vec3(1e-8),horizontal+diffuse);
}

// Infer diffuse transmission from the directional sky fraction. At
// one mean free path from the near boundary the angular response
// S = (1 + 1.5 mu) / (X + Y) for an upward ray. Mirror the estimate
// for a downward ray and join the two slopes across the horizon.
fn diffuse_transmission(sky:f32,mu:f32)->f32{
    let slope=1.5*mu;
    return saturate(1.0-abs(2.0*sky-1.0-slope)/(1.0+abs(slope)));
}

// Integrate two zenith rings with six uniformly spaced azimuths.
// Each argument sums three symmetric pairs, one reading per pair.
// The scattered field sees the mean radiance. A unit-radiance sky
// delivers pi units of horizontal irradiance, so project with 2 mu.
const SKY_LOW=0.2113248654;
const SKY_HIGH=0.7886751346;
struct IncidentSky {
    mean:vec3<f32>,
    projected:vec3<f32>,
}
fn sky_moments(low:vec3<f32>,high:vec3<f32>)->IncidentSky{
    return IncidentSky((low+high)/6.0,(SKY_LOW*low+SKY_HIGH*high)/3.0);
}
