@group(0) @binding(0) var dfg_output: texture_storage_2d<rgba16float,write>;
@group(0) @binding(1) var<storage,read_write> prefilter_output: array<vec4<f32>>;

// Prepare each mip's BRDF-only samples once per device. The first rows hold the
// full-resolution taps, the rest the taps of the filtered chain.
@compute @workgroup_size(PREFILTER_WORKGROUP)
fn prefilter_samples_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let mip=id.y%REFLECTION_MIPS;
    let chained=id.y>=REFLECTION_MIPS;
    let span=select(PREFILTER_SPANS[mip],CHAIN_SPANS[mip],chained);
    let sample=id.x;
    if sample>=span.y { return; }
    let roughness=GGX_MIN_ROUGHNESS+(1.0-GGX_MIN_ROUGHNESS)*f32(mip)/f32(REFLECTION_MIPS-1u);
    if chained {
        prefilter_output[span.x+sample]=chain_sample(sample,span.y,ggx_alpha(roughness));
        return;
    }
    let half_vector=ggx_visible_normal(vec3(0.0,0.0,1.0),ggx_alpha(roughness),ggx_sample(sample,span.y));
    let light=reflect(vec3(0.0,0.0,-1.0),half_vector);
    prefilter_output[span.x+sample]=vec4(light,max(0.0,light.z));
}

// The filter weighs a direction by D(h)*NoL. With s=sin^2 of the half angle,
// its integral outward from the normal has this closed form (up to a scale).
fn lobe_integral(s: f32, alpha: f32) -> f32 {
    let k=1.0-alpha*alpha;
    if k<1e-3 { return s-s*s; }
    let t=1.0-k*(1.0-s);
    return -((2.0-k)/t+2.0*log(t));
}
// The s inside which the lobe holds this share of its weight.
fn lobe_edge(share: f32, alpha: f32) -> f32 {
    let centre=lobe_integral(0.0,alpha);
    let goal=centre+share*(lobe_integral(0.5,alpha)-centre);
    var inner=0.0;
    var outer=0.5;
    for(var step=0u;step<24u;step++) {
        let middle=0.5*(inner+outer);
        if lobe_integral(middle,alpha)<goal { inner=middle; } else { outer=middle; }
    }
    return 0.5*(inner+outer);
}
// Equal-weight directions on a golden-angle spiral, one for each ring of equal
// weight. W is the chain level whose face-centre texel is as large as the ring.
fn chain_sample(index: u32, count: u32, alpha: f32) -> vec4<f32> {
    let n=f32(count);
    let s=lobe_edge((f32(index)+0.5)/n,alpha);
    let ring=4.0*GGX_PI*(lobe_edge(f32(index+1u)/n,alpha)-lobe_edge(f32(index)/n,alpha));
    let texel=4.0/f32(REFLECTION_SIZE*REFLECTION_SIZE);
    let radial=2.0*sqrt(s*(1.0-s));
    let turn=2.39996322973*f32(index);
    return vec4(radial*cos(turn),radial*sin(turn),1.0-2.0*s,0.5*log2(ring/texel)+CHAIN_LEVEL_BIAS);
}

@compute @workgroup_size(DFG_WORKGROUP_EDGE, DFG_WORKGROUP_EDGE)
fn dfg_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size=textureDimensions(dfg_output);
    if any(id.xy>=size) { return; }
    let nov=f32(id.x)/f32(size.x-1u);
    let roughness=GGX_MIN_ROUGHNESS+(1.0-GGX_MIN_ROUGHNESS)*f32(id.y)/f32(size.y-1u);
    let alpha=ggx_alpha(roughness);
    let a2=alpha*alpha;
    let view=vec3(sqrt(max(0.0,1.0-nov*nov)),0.0,nov);
    let sv=sqrt(a2+(1.0-a2)*nov*nov);
    var result=vec2(0.0);
    for(var sample=0u;sample<DFG_SAMPLES;sample++) {
        let half_vector=ggx_visible_normal(view,alpha,ggx_sample(sample,DFG_SAMPLES));
        let voh=clamp(dot(view,half_vector),0.0,1.0);
        let light=reflect(-view,half_vector);
        let nol=light.z;
        if nol<=0.0 || voh<=0.0 { continue; }
        let sl=sqrt(a2+(1.0-a2)*nol*nol);
        // VNDF cancels D and the outgoing cosine. This correlated-Smith
        // G2/G1 ratio is bounded by one and remains finite at NoV=0.
        let weight=nol*(nov+sv)/(nol*sv+nov*sl);
        let fc=pow(1.0-voh,5.0);
        result+=weight*vec2(1.0-fc,fc);
    }
    // Rejected directions contribute zero; never renormalize by acceptance.
    textureStore(dfg_output,vec2<i32>(id.xy),vec4(result/f32(DFG_SAMPLES),0.0,1.0));
}
