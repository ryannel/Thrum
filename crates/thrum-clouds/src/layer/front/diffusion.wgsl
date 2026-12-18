// A fresh initial value for every occupied cell on every frame.
// The other channels and the inactive cells survive all sweeps.
struct FluxCell {
    paths:u32,
    packed:u32,
}
@group(0) @binding(10) var<storage,read_write> moments: array<FluxCell>;

fn linear_cell(id:vec3<u32>, shape:vec3<u32>)->u32{
    return id.x+shape.x*(id.y+shape.y*id.z);
}

fn neighbours(ids:vec3<u32>)->vec3<u32>{
    return vec3(moments[ids.x].packed,moments[ids.y].packed,moments[ids.z].packed);
}

fn initial_light(toward:f32, away:f32, above:f32, h:f32, g:f32, medium:f32)->u32{
    let depth=(1.0-g)*toward;
    let escape=sky_escape(depth,above,h,g);
    let incidence=sqrt(0.5+0.5*h);
    let flux=slab_flux(toward,away*exp(-depth),incidence,g);
    let phi=2.0*(flux.x+flux.y)*incidence*escape;
    let k=(1.0-g)*WATER_SIGMA*medium;
    return flux_bits(k,g*exp(-(1.0-g*g)*toward),phi);
}

@compute @workgroup_size(8,4,4)
fn start_diffusion(@builtin(global_invocation_id) id:vec3<u32>){
    let shape=textureDimensions(bank);
    let initial=light_cell(id,true);
    if id.z<shape.z {moments[linear_cell(id,shape)]=initial;}
}

fn relaxation(id:vec3<u32>, finish:bool){
    let shape=textureDimensions(bank);
    let i=linear_cell(id,shape);
    let bits=moments[i].packed;
    if bits==0u {
        if finish {textureStore(light_field,id,unpack4x8unorm(moments[i].paths));}
        return;
    }
    // A nonzero word always has all six neighbours in bounds.
    let paths=unpack4x8unorm(moments[i].paths);
    let g=mix(WATER_G,ICE_G,paths.x);
    let step=storm.span.xyz/vec3<f32>(shape);
    let stride=vec3(1u,shape.x,shape.x*shape.y);
    let pos=neighbours(vec3(i)+stride);
    let neg=neighbours(vec3(i)-stride);
    let estimate=balance(bits,pos,neg,step,storm.sun.xyz,g);
    if finish {
        let centre=frontal_point((vec3<f32>(id)+0.5)/vec3<f32>(shape),storm);
        let eye=vec3(storm.lift.x,storm.occupied[1].w,storm.lift.y);
        let to_eye=eye-centre;
        let outgoing=to_eye*inverseSqrt(max(1.0,dot(to_eye,to_eye)));
        let beam=unpack4x8unorm(bits).y;
        let source=angular_source(estimate,storm.sun.xyz,outgoing,beam,g);
        let c=textureLoad(bank,id,0);
        let water=max(c.x,ICE_WEIGHT*c.y);
        let result=store_diffuse(max(0.0,source),water,0.5,id);
        textureStore(light_field,id,vec4(result,paths.yzw));
        return;
    }
    let phi=fluence(bits);
    let next=encode_fluence(phi+1.5*(estimate.phi-phi));
    moments[i].packed=(bits&65535u)|next;
}

// An invocation updates one cell and reads only face neighbours of
// the other colour. A dispatch boundary separates the two colours.
// The final full-grid read leaves the entire buffer alone.
fn half_grid(id:vec3<u32>, colour:u32)->vec3<u32>{
    return vec3(2u*id.x+((id.y+id.z+colour)&1u),id.yz);
}

@compute @workgroup_size(8,4,4)
fn diffuse_red(@builtin(global_invocation_id) id:vec3<u32>){
    relaxation(half_grid(id,0u),false);
}

@compute @workgroup_size(8,4,4)
fn diffuse_black(@builtin(global_invocation_id) id:vec3<u32>){
    relaxation(half_grid(id,1u),false);
}

@compute @workgroup_size(8,4,4)
fn finish_diffusion(@builtin(global_invocation_id) id:vec3<u32>){
    relaxation(id,true);
}
