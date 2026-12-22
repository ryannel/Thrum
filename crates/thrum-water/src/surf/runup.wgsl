// The phase-major strip follows the breaker and roller in the same texture.
// Rows may cross a texture boundary. No filtering across non-neighbour cells.
fn strip_value(index:u32)->vec4<f32> {
    let width=textureDimensions(breaker_section).x;
    return textureLoad(breaker_section,vec2<u32>(index%width,surf.strip.w+index/width),0);
}

// Extra travel time over the offshore bed, in incident periods. The
// interval pairs follow the state and the packed material labels.
fn inlet_delay(side:f32) -> f32 {
    if !SURF_RUNUP_ENABLED {return 0.;}
    let last=surf.strip.y-1u;
    let row=clamp(side/surf.beach.w+0.5*f32(last),0.,f32(last));
    let i=min(u32(row),last-1u);
    let count=surf.strip.x*surf.strip.y*surf.strip.z;
    let pair=strip_value(count+(count+1u)/2u+i);
    return mix(pair.x,pair.y,row-f32(i));
}

// Material label and signed free-boundary offset, two pairs per texel.
fn beach_label(index:u32)->vec2<f32>{
    let base=surf.strip.x*surf.strip.y*surf.strip.z;
    let pair=strip_value(base+index/2u);
    return select(pair.xy,pair.zw,(index&1u)!=0u);
}
fn label_row(index:u32,f:vec2<f32>)->vec2<f32>{
    let next=index+surf.strip.x;
    return mix(mix(beach_label(index),beach_label(index+1u),f.x),
               mix(beach_label(next),beach_label(next+1u),f.x),f.y);
}

struct BeachSample {
    label:f32,
    turn:f32,
    field: vec4<f32>,
    weight:f32,
    rates:vec3<f32>,
}

// Same pressure bound and integral harmonics as agitation::runup.
// Freeze the energy envelope for the oscillatory slope and rate.
fn swash_motion(x:vec2<f32>,axis:vec2<f32>,other:vec2<f32>,p:f32,d:f32,power:f32)->vec4<f32>{
    if d<=0. || power<=0. {return vec4(0.);}
    let k=pow(power,2./3.);
    let scale=SURF_TAU/(8.*surf.carrier.z);
    let a=vec4(3.,-4.,6.,-9.);
    let b=vec4(4.,7.,11.,17.);
    let n=max(vec4(1.),floor(sqrt(9.81*scale*sqrt(a*a+b*b))/surf.carrier.w+0.5));
    let inv=vec4(1.)/(surf.carrier.w*n);
    let angle=scale*(a*x.x+b*x.y)-n*(SURF_TAU*p);
    let pressure=2.*k/(3.*9.81*sqrt(0.5*dot(inv,inv)));
    let gradient=scale*dot(sqrt(a*a+b*b),inv);
    let speed=min(min(pressure,sqrt(k/3.)),min(0.5*d/dot(inv,vec4(1.)),1./gradient));
    let v=sin(angle);
    let dx=-scale*(axis*dot(a*inv,v)+other*dot(b*inv,v));
    return speed*vec4(dx,dot(v,vec4(1.)),dot(cos(angle),inv));
}

fn beach_at(point:vec2<f32>,phase:f32,shift:vec2<f32>)->BeachSample {
    var sample:BeachSample;
    let axis=surf.transect.zw;
    let other=vec2(-axis.y,axis.x);
    let rel=point-surf.transect.xy;
    let s=dot(rel,axis)-surf.beach.x;
    let side=dot(rel,other);
    let half_width=0.5*f32(surf.strip.y-1u);
    let uv=vec2(s,side)/surf.beach.zw+vec2(0.,half_width);
    let edge=min(f32(surf.strip.x-1u)-uv.x,half_width-abs(uv.y-half_width));
    if s<=0.0 || edge<=0.0 {return sample;}
    sample.weight=smoothstep(0.,surf.beach.y,s)*smoothstep(0.,2.,f32(surf.strip.x-1u)-uv.x)*
        smoothstep(0.,2.,half_width-abs(uv.y-half_width));

    // Remove the alongshore phase delay already included in the inflow.
    // Row zero is at the END of the first interval.
    let p=fract(phase+side*dot(surf.carrier.xy,other)/SURF_TAU+inlet_delay(side))*f32(surf.strip.z);
    let frame=u32(p)%surf.strip.z;
    let advance=surf.strip.x*surf.strip.y;
    let base=u32(uv.x)+u32(uv.y)*surf.strip.x;
    let before=base+((frame+surf.strip.z-1u)%surf.strip.z)*advance;
    let after=base+frame*advance;
    let f=fract(uv);
    let t=fract(p);
    let a=strip_value(before);
    let b=strip_value(before+1u);
    let c=strip_value(before+surf.strip.x);
    let d=strip_value(before+surf.strip.x+1u);
    let e=strip_value(after);
    let g=strip_value(after+1u);
    let h=strip_value(after+surf.strip.x);
    let k=strip_value(after+surf.strip.x+1u);
    let old=mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
    let now=mix(mix(e,g,f.x),mix(h,k,f.x),f.y);
    let motion=mix(label_row(before,f),label_row(after,f),t);
    sample.label=motion.x;
    sample.turn=motion.y;
    sample.field=mix(old,now,t);
    let corners=mix(vec4(a.x,b.x,c.x,d.x),vec4(e.x,g.x,h.x,k.x),t);
    let dx=mix(corners.y-corners.x,corners.w-corners.z,f.y)/surf.beach.z;
    let dy=mix(corners.z-corners.x,corners.w-corners.y,f.x)/surf.beach.w;
    let dt=(now.x-old.x)*f32(surf.strip.z)*surf.carrier.w/SURF_TAU;
    let ripple=swash_motion(vec2(s,side),axis,other,p/f32(surf.strip.z),sample.field.x,sample.field.w);
    sample.field.x+=ripple.w;
    // The prepared flow includes the static delay. The moving part
    // of the front changes both the alongshore slope and the rate.
    let rate=(dt+ripple.z)*SURF_TAU/surf.carrier.w;
    sample.rates=vec3(axis*dx+other*dy,dt)+ripple.xyz-rate*vec3(other*shift.x,shift.y);
    return sample;
}
