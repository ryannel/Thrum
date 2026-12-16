struct Skin {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) medium: vec3<f32>,
    @location(3) delta: vec3<f32>,
    @location(4) material: vec2<f32>,
    @location(5) @interpolate(flat) sun_radius:f32,
    @location(6) turbulence:vec2f,
}
@vertex fn liquid_vertex(@location(0) p:vec3<f32>, @location(1) n:vec3<f32>,
    @location(2) medium:vec3<f32>, @location(3) delta:vec3<f32>, @location(4) material:vec2<f32>, @location(5) sun_radius:f32, @location(6) turbulence:vec2f) -> Skin {
    return Skin(view.view_proj * vec4(p,1.0),p,n,medium,delta,material,sun_radius,turbulence);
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
    let jet = clamp(input.medium.z,0.0,1.0);
    let p=input.world;
    // Resolve only the filaments larger than a pixel. The unresolved part
    // returns to the local mean instead of making pin lights at a distance.
    let footprint=max(length(dpdx(p)),length(dpdy(p)));
    let fine=1.0-smoothstep(0.006,0.037,footprint);
    let exposure=length(input.delta)/max(.001,input.medium.x);
    let detail=JetDetail(input.material,dpdx(input.material),dpdy(input.material),input.turbulence,exposure);
    let wave=jet_slope(detail);
    let turbulent=input.turbulence.x>0.;
    let uv=input.material*select(1.,input.medium.x*0.5,turbulent);
    let seed=local_variation(uv*vec2(9.4,6.3));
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
    let raw=normalize(input.normal+mix(free,slope,clamp(jet+air,0.,1.)));
    let base=normalize(select(-input.normal,input.normal,dot(input.normal,v)>0.));
    var n=select(-raw,raw,dot(raw,v)>0.);
    if turbulent {
        let facet=corrugated(base,jet_axis(base,input.delta),wave.xy);
        n=select(base,facet,dot(facet,v)>0.);
    }
    let sun=environment_sun_direction();
    let direct = sun_irradiance(p);
    let scale=environment_storage_scale();
    let extent=view_aux.viewport_inv_viewport.xy;
    let fog=environment_aerial(p,input.clip.xy*view_aux.viewport_inv_viewport.zw);
    let variance=select(mix(0.000018,0.0027,clamp(air+jet,0.,1.)),0.000018+wave.z,turbulent);
    let highlight=liquid_glitter(n,v,sun,variance,input.sun_radius);
    let thickness=max(0.,input.medium.x);
    // Average radiance across a half-frame exposure. Refraction and
    // total internal reflection are nonlinear in the two interface
    // normals. Filtering just the slope gives an opaque-looking ribbon.
    // The fallback and every receiver evaluate one path.
    let count=select(1u,4u,LIVE_BACKGROUND && turbulent && detail.exposure>0.);
    var radiance=vec3(0.);
    var opacity=0.;
    for(var i=0u;i<count;i++){
        var subsample=detail;
        if count>1u {
            let time=(f32(i)+0.5)/f32(count)-0.5;
            subsample.label.y+=time*detail.exposure;
            subsample.exposure/=f32(count);
            let slope_i=jet_slope(subsample);
            let face=corrugated(base,jet_axis(base,input.delta),slope_i.xy);
            n=select(base,face,dot(face,v)>0.);
        }
        let nv=clamp(dot(n,v),0.0,1.0);
        let single=water_fresnel(nv);
        // A round stream exposes an exit interface too.
        let reflection=reflect(-v,n);
        let diffuse=(environment_diffuse(n)+direct*max(dot(sun,n),0.0))*0.31831;
        let sky=environment_reflection(reflection,sqrt(2.*variance),nv).radiance;
        let bounced=local_trace(p,reflection,2.4,extent);
        let reflected=mix(sky*scale,bounced.colour,bounced.confidence);
        let incoming=refract(-v,n,1./1.333);
        var stream=StreamPath(0.,incoming,0.);
        if jet>0. {
            stream=stream_path(select(n,base,turbulent),incoming,input.delta,thickness,subsample);
        }
        // Sum internal returns between the two lossless interfaces.
        let back=stream.reflected;
        let escape=(1.-single)*(1.-back)/max(1.e-6,1.-single*back);
        let fresnel=mix(single,1.-escape,jet);
        let column=thickness/max(0.37,-dot(incoming,n));
        let transit=mix(0.,stream.length_m,jet);
        let next=mix(incoming,stream.direction,jet);
        let exit=p+transit*incoming;
        let hit=local_trace(exit,next,mix(1.3*column,3.,jet),extent);
        let path=mix(mix(column,hit.distance,hit.confidence),transit,jet);
        let absorption=exp(-path*vec3(.62,.27,.20));
        let displacement=view.view_proj*vec4(p+(incoming+v)*min(0.38,path),1.0);
        let projected=(displacement.xy/displacement.w * vec2(0.5,-0.5)+0.5)*extent;
        let offset=clamp(projected-input.clip.xy,vec2(-16.0),vec2(16.0));
        let screen=local_radiance(input.clip.xy+offset,extent);
        let far=environment_reflection(next,0.04,1.).radiance;
        let secondary=view.view_proj*vec4(exit,1.);
        let at=(secondary.xy/secondary.w*vec2(.5,-.5)+.5)*extent;
        let rim=min(at,extent-at);
        let resolve=smoothstep(0.,2.,min(rim.x,rim.y))*smoothstep(0.,.1,-next.y);
        var behind=hit.colour;
        if hit.confidence<1. {
            var miss=screen;
            if LIVE_BACKGROUND && jet>0. {
                var observed=far*scale;
                if resolve>0. {
                    let source=clear_background(p,secondary,input.clip.xy,extent);
                    observed=mix(observed,local_radiance(source,extent),resolve);
                }
                miss=mix(screen,observed,jet);
            }
            behind=mix(miss,hit.colour,hit.confidence);
        }
        let scatter=diffuse*vec3(0.028,0.19,0.22)*(1.0-absorption);
        let clear=reflected*fresnel+scale*(direct*highlight+scatter*(1.0-fresnel));
        let bubble=diffuse*vec3(0.53,0.59,0.59);
        let colour=mix(clear,bubble*scale,air)*fog.transmission+scale*fog.scatter;
        let transmission=absorption*(1.0-fresnel)*(1.0-air);
        // Without a live background the opaque copy can be beneath the
        // current sea. Blend a narrow stream over the loaded attachment.
        let weight=select(mix(1.0,0.19+0.14*abs(streak)*fine,jet),1.,LIVE_BACKGROUND);
        let coverage=1.0-(1.0-weight)*transmission.g;
        let transmitted=behind*transmission*weight;
        radiance+=colour+transmitted;
        opacity+=coverage;
    }
    let colour=radiance/f32(count);
    let coverage=opacity/f32(count);
    let now=view.unjittered_view_proj*vec4(p,1.0);
    let old=view.previous_view_proj*vec4(p-input.delta,1.0);
    let motion=(old.xy/max(0.001,old.w)-now.xy/now.w)*extent*vec2(0.5,-0.5);
    return LiquidOutput(vec4(colour,coverage),motion,0.38+0.62*jet);
}
