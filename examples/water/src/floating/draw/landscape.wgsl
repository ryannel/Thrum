// 64 signed millimetre readings at metre intervals along the reach.
// Instanced plants use the same slots for root, orientation and bend.
struct ShoreVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec3<f32>,
    @location(3) a: vec4<u32>,
    @location(4) b: vec4<u32>,
    @location(5) c: vec4<u32>,
    @location(6) d: vec4<u32>,
    @location(7) e: vec4<u32>,
    @location(8) f: vec4<u32>,
    @location(9) g: vec4<u32>,
    @location(10) h: vec4<u32>,
    @location(11) valid: u32,
}

fn bank_level(table: array<vec4<u32>,8>, i: u32) -> f32 {
    let pair=table[i>>3u][(i>>1u)&3u];
    let bits=extractBits(bitcast<i32>(pair), (i&1u)*16u,16u);
    return 0.001*f32(bits);
}

@vertex fn shore_vertex(input: ShoreVertex) -> FloatingFragment {
    let bend=bitcast<vec4<f32>>(input.c);
    let world=vec4(shore_position(input.position,input.a,input.b,bend.xy,input.valid),1.0);
    var out: FloatingFragment;
    out.position=view.view_proj*world;
    out.current_clip=view.unjittered_view_proj*world;
    out.clip_delta=view.previous_view_proj*world - out.current_clip;
    out.world=world.xyz;
    out.object_position=world.xyz;
    out.normal=input.normal;
    out.valid=input.valid&1u;
    out.colour=input.colour;
    if (input.valid&4u)!=0u {
        let turn=bitcast<vec4<f32>>(input.b);
        out.normal=shore_rotation(turn.xy,input.normal);
        if (input.valid&8u)!=0u {
            // Inverse transpose of the local bend, with the same derivative
            // for the two sides of each section.
            let d=bend.xy*input.position.y;
            out.normal.y=(out.normal.y-dot(d,out.normal.xz))/(1.-0.5*dot(d,d));
            let previous=shore_position(input.position,input.a,input.b,bend.zw,input.valid);
            out.clip_delta=view.previous_view_proj*vec4(previous,1.)-out.current_clip;
        }
        out.colour*=vec3(turn.z,1.,2.-turn.z)*turn.w;
        out.wet_line=-65504.;
        return out;
    }
    let levels=array<vec4<u32>,8>(input.a,input.b,input.c,input.d,input.e,input.f,input.g,input.h);
    let station=select(input.position.z+41.0,(input.position.z+115.)*(63./230.),(input.valid&2u)!=0u);
    let at=clamp(station,0.0,63.0);
    let k=min(u32(at),62u);
    out.wet_line=mix(bank_level(levels,k),bank_level(levels,k+1u),at-f32(k));
    return out;
}

// Material flags use the signs of the three albedo components. Every triangle
// belongs to one class. Main and secondary views read the same bank film.
fn shore_seed(p: vec2<f32>) -> vec3<f32> {
    var a = fract(p.xyx * vec3(0.1031,0.1030,0.0973));
    a += dot(a, a.yxz + 33.33);
    return fract((a.xxy + a.yxx)*a.zyx);
}

fn shore_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let r = fract(p);
    let k = r*r*(3.0-2.0*r);
    return mix(mix(shore_seed(i).x,shore_seed(i+vec2(1.0,0.0)).x,k.x),
        mix(shore_seed(i+vec2(0.0,1.0)).x,shore_seed(i+1.0).x,k.x),k.y);
}

// Return cap height, gravel colour and ambient visibility. A smaller exposed
// cap leaves dark fine sand visible in the gap between adjacent stones.
fn gravel(p:vec2<f32>) -> vec3<f32> {
    let i=floor(p);
    let f=fract(p);
    var d=8.0;
    var runner=8.0;
    var c=vec3(0.0);
    for(var x= -1;x<=1;x++){
        for(var y= -1;y<=1;y++){
            let cell=vec2<f32>(f32(x),f32(y));
            let jitter=shore_seed(i+cell);
            let delta=cell+0.12+jitter.xy*0.76-f;
            let seed=fract(jitter.yzx*vec3(31.7,47.2,17.1));
            let axis=seed.xy-0.5;
            let u=dot(axis,delta);
            let r=0.16+0.41*seed.z;
            let size=(dot(delta,delta)+u*u*5.8)/(r*r);
            if size<d{runner=d;d=size;c=jitter;}else{runner=min(size,runner);}
        }
    }
    // Weighted cells separate overlapping caps. The rim fades into fines.
    let gap=smoothstep(0.0,0.42,runner-d);
    let h=1.0-d;
    return vec3(max(0.0,h)*(0.55+0.45*gap),c.z,smoothstep(-0.2,0.21,h)*gap);
}

// Keep the grain at the same world scale where the bed turns up a bank.
// Flat ground only needs the horizontal projection.
fn bank_weights(n:vec3<f32>) -> vec3<f32> {
    let a=max(abs(n)-0.25,vec3(0.0));
    let w=a*a*a;
    return w/(w.x+w.y+w.z);
}

fn bank_noise(p:vec3<f32>,w:vec3<f32>) -> f32 {
    var value=0.0;
    if w.x>0.0 { value+=w.x*shore_noise(p.zy); }
    if w.y>0.0 { value+=w.y*shore_noise(p.xz); }
    if w.z>0.0 { value+=w.z*shore_noise(p.xy); }
    return value;
}

fn bank_gravel(p:vec3<f32>,w:vec3<f32>,offset:vec2<f32>) -> vec3<f32> {
    var value=vec3(0.0);
    if w.x>0.0 { value+=w.x*gravel(p.zy+offset); }
    if w.y>0.0 { value+=w.y*gravel(p.xz+offset); }
    if w.z>0.0 { value+=w.z*gravel(p.xy+offset); }
    return value;
}

fn floating_colour(input:FloatingFragment)->vec3<f32>{
    let p=input.world;
    let v=normalize(view.camera_xyz_time.xyz-p);
    let l=light.direction_to_light.xyz;
    let n0=normalize(input.normal);
    let flag=input.colour;
    let spur=flag.r<0.0 && flag.g<0.0;
    let ground=flag.g<0.0 && !spur;
    let stone=flag.r<0.0 && !spur;
    let leaf=flag.b<0.0 && !spur;
    let alpine=flag.b<0.0 && spur;
    // At the skyline a smooth normal can already face away on a visible
    // triangle. Keep terrain normals pointing out of the slope. The
    // view-facing correction below handles grazing rays.
    var n=select(-n0,n0,ground || stone || spur || dot(n0,v)>=0.0);
    var base=abs(flag);
    var roughness=0.76;
    var occlusion=0.91;
    let dx=dpdx(p);
    let dy=dpdy(p);
    let footprint=max(length(dx),length(dy));
    let coord=p.xz+vec2(0.38,0.72)*p.y;
    // Reuse the bank frequencies at the scale of outcrops and talus on
    // the survey spurs. Dip the bedding across the face in world space.
    let bedrock=vec2(0.91*p.x-0.44*p.z,p.y-0.19*p.x+0.12*p.z);
    let rock_scale=select(1.,4.,alpine);
    let st=select(coord,bedrock*vec2(0.013,0.023)*rock_scale,spur);
    let stratum=shore_noise(st*0.46);
    let low=shore_noise(st*2.7+stratum*1.72);
    let weights=select(vec3(0.0,1.0,0.0),bank_weights(n),ground || stone);
    let grain_pos=select(vec3(st.x,p.y,st.y),p,ground || stone);
    let pebble=bank_noise(grain_pos*17.6+low,weights);
    var grain=0.5;
    var sand=0.5;
    if (ground || stone) && footprint<0.08 {
        grain=bank_noise(p*85.0,weights);
        if footprint<0.033 {sand=bank_noise(p*224.0,weights);}
    }
    let fine=1.0-smoothstep(0.002,0.012,footprint);
    let coarse=1.0-smoothstep(0.012,0.061,footprint);
    var height=0.0;
    var wet=0.0;
    if spur {
        let ridges=1.-abs(2.*stratum-1.);
        let blocks=1.-abs(2.*low-1.);
        let grit=1.-smoothstep(0.65,2.4,footprint*rock_scale);
        let facets=1.-smoothstep(4.,15.,footprint*rock_scale);
        let fissure=1.-smoothstep(0.,0.19,blocks);
        let joint=facets*(blocks-0.5-0.4*fissure);
        base*=0.47+0.83*ridges+0.72*joint+0.61*grit*(pebble-0.5);
        height=(7.1*(ridges-0.5)+1.72*joint+0.38*grit*(pebble-0.5))/rock_scale;
        occlusion*=1.-0.42*facets*fissure;
    }
    if ground || stone{
        let stain=input.wet_line;
        wet=1.0-smoothstep(0.025,0.19,p.y-stain-0.13*(low-0.4));
        let shelf=0.5+0.26*(stratum-0.5)+0.21*(low-0.5);
        let mineral=mix(vec3(0.76,0.86,1.02),vec3(1.21,1.04,0.79),shelf);
        let mottle=0.85+(low-0.5)*0.43+(pebble-0.5)*0.48+(grain-0.5)*0.57*coarse+(sand-0.5)*0.35*fine;
        base*=mineral*mottle;
        if ground{
            let beach=smoothstep(0.28,0.4,flag.r);
            let cover=smoothstep(0.03,0.28,base.g/base.r-0.91);
            let distortion=vec2(low,pebble)*0.47+stratum+vec2(grain,sand)*0.092;
            var field=vec3(0.0,0.5,0.0);
            if coarse>0.0 && cover<1.0 && beach<1.0 {
                field=bank_gravel(p*16.8,weights,distortion);
            }
            let amount=smoothstep(0.24,0.81,0.61*stratum+0.46*low+0.32*pebble-0.1)*(1.0-cover)*(1.0-beach);
            let cobble=amount*coarse*field.z;
            let quartz=mix(vec3(0.29,0.35,0.39),vec3(1.68,1.54,1.45),field.y);
            base*=mix(vec3(1.0),quartz,cobble);
            height=0.0068*field.x*amount*coarse+0.0036*pebble*coarse+0.0019*grain*coarse+0.00063*sand*fine;
            occlusion*=mix(1.0,0.52+0.48*field.x,amount*coarse)*(1.0-0.25*cover);
            let ripple=sin((p.z+0.72*sin(p.x*0.61)+low*0.051)*63.0);
            height+=0.00084*ripple*coarse*beach;
            // Keep mineral outcrops exposed where soil cannot rest.
            // Evaluate in the vertical plane of the bank as well as xz:
            // a near-vertical fracture has little horizontal footprint.
            let ledge=p.y-0.18*p.x+0.12*p.z;
            let block=vec2(0.7*p.x+p.z,ledge);
            let scar=1.-smoothstep(0.52,0.87,n.y+0.32*(low-0.5)+0.26*(stratum-0.5));
            let outcrop=scar*(1.-beach)*smoothstep(0.15,1.,p.y-stain);
            if outcrop>0. {
                let broad=shore_noise(block*vec2(0.82,1.66)+0.73*stratum);
                let shard=shore_noise(block*vec2(4.5,2.2)+vec2(stratum,0.4*low));
                let veins=shore_noise(block*vec2(8.,27.)+vec2(shard,1.9*broad));
                let crack=1.-smoothstep(0.,max(0.075,0.55*footprint),abs(broad+0.13*shard-0.57));
                let tint=smoothstep(0.23,0.79,0.37*stratum+0.34*broad+0.29*shard);
                let mineral_rock=mix(vec3(0.038,0.045,0.051), vec3(0.202,0.177,0.146),tint);
                let rock=mineral_rock*(0.6+0.70*shard+0.45*(veins-0.5)*coarse)*(1.-0.65*crack);
                base=mix(base,rock,outcrop);
                let joints=(0.047*broad+0.018*shard-0.012*crack)*(1.-smoothstep(0.09,0.55,footprint));
                height+=outcrop*(joints+0.006*veins*coarse);
                occlusion*=1.-outcrop*(0.37*crack+0.21*(1.-tint));
            }
        }else{
            let strata=coord*vec2(3.0,9.0)+vec2(0.0,3.8*p.y)+pebble*0.37;
            let fissure=1.0-smoothstep(0.0,0.058,abs(shore_noise(strata)-0.44));
            let lichens=low*0.52+0.27*pebble+0.31*grain+0.14*fine*(sand-0.5);
            let moss=smoothstep(0.50,0.73,lichens)*max(n.y,0.0)*(1.0-wet);
            base=mix(base,vec3(0.096,0.131,0.043)*mottle,moss);
            base*=1.0-0.34*coarse*fissure;
            base*=1.+0.46*(sand-0.5)*fine+0.33*(grain-0.5)*coarse;
            height=(0.0048*pebble-0.0021*fissure+0.0013*grain)*coarse+0.00052*fine*sand;
        }
        roughness=mix(0.81,0.29+0.16*grain,wet);
        base*=1.0-0.37*wet;
    }
    // Surface-gradient bump in world metres. Keep it continuous across the
    // horizon and below one-pixel grain widths.
    let u=cross(dy,n);
    let w=cross(n,dx);
    let det=dot(dx,u);
    let bump=(u*dpdx(height)+w*dpdy(height))*sign(det)/max(1.0e-9,abs(det));
    n=normalize(n-clamp(bump,vec3(-0.57),vec3(0.57)));
    if leaf{
        n=normalize(n+vec3(0.0,0.55,0.0));
        let growth=0.66*stratum+0.34*pebble;
        base*=0.46+1.04*growth;
        occlusion=0.64+0.29*growth;
    }
    if alpine {
        let shelves=0.55*stratum+0.45*low;
        let snow=smoothstep(74.0,95.0,p.y+32.0*(shelves-0.5))*smoothstep(0.54,0.82,n.y+(shelves-0.5)*0.46);
        base=mix(base,vec3(0.73,0.79,0.84),snow);
    }
    // A height perturbation cannot turn the visible face inside out.
    n=normalize(n+v*max(0.055-dot(n,v),0.0));
    let path=receiver_sun(p,n,input.position);
    let sun=sun_irradiance(p)*path.factor;
    // The light field measures mean depth. A whole sand or gravel
    // pixel doesn't lose its air-side highlights at the instant that
    // mean crosses zero. Match the shallow interface's coverage.
    let bed=ground || stone;
    let submerged=smoothstep(0.,0.095,path.depth);
    let coat=roughness;
    if bed {roughness=mix(coat,0.81,submerged);}
    var direct=receiver_direct(base,0.0,roughness,n,l,v,sun,p,path.depth);
    if bed && path.depth>0. && submerged<1. {
        let film=receiver_direct(base,0.,coat,n,l,v,sun,p,0.);
        direct=mix(film,direct,submerged);
    }
    let back=select(vec3(0.0),base*sun*0.15*max(0.0,dot(-n,l)),leaf);
    return opaque_radiance(receiver_vertex(input), base, 0., roughness, n, v, occlusion,
        direct, back, path.depth > 0.).rgb;
}
