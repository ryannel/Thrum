// Diffuse solar irradiance in a finite cloud. Use the first two
// angular moments, scalar fluence and vector flux. The direct and
// delta-scaled forward lobes remain separate throughout.
const MAX_TRANSPORT=WATER_SIGMA*(1.0-WATER_G);

// Store transport extinction and g times the delta-scaled beam in
// the low bytes, then fluence in 4.12 fixed point. Reserve zero for
// free space, including the outermost layer of the padded bank.
fn encode_fluence(value:f32)->u32{
    return u32(clamp(4096.0*value+0.5,0.0,65535.0))<<16u;
}

fn flux_bits(transport:f32, beam:f32, phi:f32)->u32{
    let low=pack4x8unorm(vec4(transport/MAX_TRANSPORT,beam,0.0,0.0));
    return max(1u,low&255u)|(low&65280u)|encode_fluence(phi);
}

fn fluence(bits:u32)->f32{
    return f32(bits>>16u)*(1.0/4096.0);
}

// Integrate the diffusion law over half a cell at each side of
// the face. The resistance tends to 3 k dx/2 in the thick limit.
// Two transparent halves still cost at least one, bounding the
// transfer from a bright cell into a dark one.
fn half_resistance(tau:vec3<f32>)->vec3<f32>{
    let delta=1.5*tau;
    return sqrt(vec3(0.25)+delta*delta);
}

// Outgoing flux on each of three faces is weight*phi - incoming.
// Both cells use the same sum of resistances and the same beam term
// with opposite normals. At a free boundary use F_out=phi_face/2.
struct Faces {
    weight:vec3<f32>,
    incoming:vec3<f32>,
}

fn faces(bits:vec3<u32>, step:vec3<f32>, here:vec3<f32>, sun:vec3<f32>, flux:vec3<f32>)->Faces{
    let k=vec3<f32>(bits&vec3(255u))*(MAX_TRANSPORT/255.0);
    let beam=vec3<f32>((bits>>vec3(8u))&vec3(255u))*(1.0/255.0);
    let phi=vec3<f32>(bits>>vec3(16u))*(1.0/4096.0);
    let other=select(vec3(2.0),half_resistance(step*k),bits!=vec3(0u));
    let w=1.0/(here+other);
    return Faces(w,w*(phi+sun*(flux+other*beam)));
}

struct Balance {
    phi:f32,
    flow:vec3<f32>,
}

// For delta-scaled beam B and transport extinction k, the source
// per metre is k (1+g) B. Solve for the fluence whose net outgoing
// power matches it. Recover the centred flux from those same faces.
fn balance(bits:u32, pos:vec3<u32>, neg:vec3<u32>, step:vec3<f32>, sun:vec3<f32>, g:f32)->Balance{
    let raw=unpack4x8unorm(bits);
    let k=raw.x*MAX_TRANSPORT;
    let r=half_resistance(step*k);
    let a=faces(pos,step,r,sun,r*raw.y);
    let b=faces(neg,step,r,-sun,r*raw.y);
    let inv=1.0/step;
    let source=k*(1.0+1.0/g)*raw.y;
    let phi=(source+dot(a.incoming+b.incoming,inv))/dot(a.weight+b.weight,inv);
    let flow=0.5*((a.weight-b.weight)*max(0.0,phi)-(a.incoming-b.incoming));
    return Balance(phi,flow);
}

fn limit_flux(flow:vec3<f32>, phi:f32)->vec3<f32>{
    return flow*min(1.0,phi*inverseSqrt(max(1.e-10,dot(flow,flow))));
}

// A forward component retains direction near the lit face. Its
// first moment is g' times the aligned flux, with g'=g/(1+g)
// after delta scaling. Keep the angular integral equal to phi and
// bound the remaining linear term so no direction emits below zero.
fn angular_source(energy:Balance, sun:vec3<f32>, outgoing:vec3<f32>, beam:f32, g:f32)->f32{
    let phi=max(0.0,energy.phi);
    let flow=limit_flux(energy.flow,phi);
    let reduced=g/(1.0+g);
    let aligned=max(0.0,dot(flow,-sun))*sqrt(min(1.0,beam/g));
    let narrow=aligned*reduced/(g*g);
    let rest=max(0.0,phi-narrow);
    let side=flow+aligned*sun;
    let moment=limit_flux(3.0*reduced*side,rest);
    let forward=phase_hg(g*g,dot(-sun,outgoing));
    return narrow*forward+(rest+dot(moment,outgoing))*0.07957747;
}
