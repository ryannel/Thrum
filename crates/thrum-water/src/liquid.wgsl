// The colour copy precedes late effects. Straight-through light from the live
// surface remains visible through the jet by blending over the loaded scene.
@group(1) @binding(1) var local_background: texture_2d<f32>;

struct Skin {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) medium: vec3<f32>,
    @location(3) delta: vec3<f32>,
    @location(4) material: vec2<f32>,
}
@vertex fn liquid_vertex(@location(0) p:vec3<f32>, @location(1) n:vec3<f32>,
    @location(2) medium:vec3<f32>, @location(3) delta:vec3<f32>, @location(4) material:vec2<f32>) -> Skin {
    return Skin(view.view_proj * vec4(p,1.0),p,n,medium,delta,material);
}

struct LiquidOutput {
    @location(0) colour:vec4<f32>,
    @location(1) motion:vec2<f32>,
    @location(2) reactive:f32,
}

fn local_hash(p:vec2<f32>) -> f32 {
    var g=fract(p.xyx*vec3(0.1031,0.1030,0.0973));
    g+=dot(g,g.yzx+33.33);
    return fract((g.x+g.y)*g.z);
}
fn local_variation(p: vec2<f32>) -> f32 {
    let ij=floor(p);
    let st=fract(p);
    let uv=st*st*(3.0-2.0*st);
    let lo=mix(local_hash(ij),local_hash(ij+vec2(1.0,0.0)),uv.x);
    let hi=mix(local_hash(ij+vec2(0.0,1.0)),local_hash(ij+vec2(1.0)),uv.x);
    let footprint=max(length(dpdx(p)),length(dpdy(p)));
    return (2.0*mix(lo,hi,uv.y)-1.0)*(1.0-smoothstep(0.42,1.2,footprint));
}
fn local_radiance(xy:vec2<f32>,extent:vec2<f32>) -> vec3<f32> {
    let base=clamp(xy-0.5,vec2(0.0),extent-1.0);
    let w=fract(base);
    let a=vec2<i32>(base);
    let b=min(a+vec2(1),vec2<i32>(extent)-vec2(1));
    let lo=mix(textureLoad(local_background,a,0).rgb,
        textureLoad(local_background,vec2(b.x,a.y),0).rgb,w.x);
    let hi=mix(textureLoad(local_background,vec2(a.x,b.y),0).rgb,
        textureLoad(local_background,b,0).rgb,w.x);
    return mix(lo,hi,w.y);
}
@fragment fn liquid_fragment(input:Skin) -> LiquidOutput {
    let v=normalize(view.camera_xyz_time.xyz-input.world);
    let t=view.camera_xyz_time.w;
    let jet = clamp(input.medium.z,0.0,1.0);
    let p=input.world;
    // Resolve only the filaments larger than a pixel. The unresolved part
    // returns to the local mean instead of making pin lights at a distance.
    let footprint=max(length(dpdx(p)),length(dpdy(p)));
    let fine=1.0-smoothstep(0.006,0.037,footprint);
    let uv=input.material;
    let seed=local_variation(uv*vec2(9.4,6.3)+vec2(0.0,-0.73*t));
    let filament=uv+vec2(0.022*seed,0.0);
    let rib=local_variation(filament*vec2(61.0,10.8));
    let streak=local_variation(filament*vec2(148.0,33.0)+vec2(83.0,13.0));
    let speck=local_variation(uv*260.0+vec2(0.4*seed,0.5*streak));
    let aeration=clamp(input.medium.y,0.0,1.0);
    // Streams stretch bubbles along the jet. At impact the film shreds
    // and spreads in both directions across the receiving surface.
    let swirl=vec2(0.008*seed+0.004*streak,0.009*rib);
    let blotch=local_variation((uv+swirl)*32.0);
    let fleck=local_variation((uv-swirl)*109.0);
    let clusters=1.0+1.3*blotch+0.72*fleck+0.53*fine*speck;
    let strands=1.0+0.53*rib+0.64*streak+0.5*speck;
    let air=clamp(aeration*mix(clusters,strands,jet),0.0,0.98);
    let slope=vec3(0.104*rib+0.069*streak,0.048*seed,0.095*streak-0.041*speck);
    let free=vec3(0.006*seed,0.0,0.006*rib);
    let raw = normalize(input.normal + mix(free,slope,clamp(jet+air,0.0,1.0)));
    let n=select(-raw,raw,dot(raw,v)>0.0);
    let nv=clamp(dot(n,v),0.0,1.0);
    let single=0.020373 + 0.979627*pow(1.0-nv,5.0);
    // A round stream exposes an exit interface too. At grazing angles a
    // reflected highlight shares the pixel with its bright opposite rim.
    let fresnel=mix(single,2.0*single/(1.0+single),jet);
    let reflection=reflect(-v,n);
    let sun=environment_sun_direction();
    let direct = sun_irradiance(p);
    let diffuse=(environment_diffuse(n)+direct*max(dot(sun,n),0.0))*0.31831;
    let glint=clamp(dot(reflection,sun),0.0,1.0);
    let highlight=pow(glint,mix(570.0,148.0,jet));
    let reflected=environment_reflection(reflection,0.07+0.08*jet,nv).radiance;
    let backlit=jet*pow(clamp(dot(refract(-v,n,0.75),sun),0.0,1.0),24.0);
    let column=max(input.medium.x,0.0)/max(0.37,nv);
    let absorption=exp(-column*vec3(1.34,0.56,0.37));
    let displacement=view.view_proj*vec4(p+(refract(-v,n,0.75)+v)*min(0.38,column),1.0);
    let extent=view_aux.viewport_inv_viewport.xy;
    let projected=(displacement.xy/displacement.w * vec2(0.5,-0.5)+0.5)*extent;
    let offset=clamp(projected-input.clip.xy,vec2(-16.0),vec2(16.0));
    let behind=local_radiance(input.clip.xy+offset,extent);
    let fog=environment_aerial(p,input.clip.xy*view_aux.viewport_inv_viewport.zw);
    let scatter=diffuse*vec3(0.028,0.19,0.22)*(1.0-absorption);
    let interface_light=reflected*fresnel+direct*(highlight*(0.13+0.39*jet)+0.085*backlit);
    let clear=interface_light+scatter*(1.0-fresnel);
    let bubble=diffuse*vec3(0.78,0.89,0.92);
    let colour=(mix(clear,bubble,air)*fog.transmission+fog.scatter)*environment_storage_scale();
    let transmission=absorption*(1.0-fresnel)*(1.0-air);
    // The refraction copy can contain the seafloor where the current frame
    // already drew sea. Narrow streams transmit most incident light from
    // that live surface, adding the refracted opaque sample only in the core.
    let weight=mix(1.0,0.19+0.14*abs(streak)*fine,jet);
    let coverage=1.0-(1.0-weight)*transmission.g;
    let transmitted=behind*transmission*weight;
    let now=view.unjittered_view_proj*vec4(p,1.0);
    let old=view.previous_view_proj*vec4(p-input.delta,1.0);
    let motion=(old.xy/max(0.001,old.w)-now.xy/now.w)*extent*vec2(0.5,-0.5);
    return LiquidOutput(vec4(colour+transmitted,coverage),motion,0.38+0.62*jet);
}
