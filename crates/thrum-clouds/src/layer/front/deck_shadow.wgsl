// A section through a deck stores the extinction-weighted first
// and second moments of travel along each solar ray. This locates
// the dense part of a roll between fixed height samples.
fn deck_section() -> CloudSection {
    let curve=select(0.0,PLANET_BEND,storm.overturn.w>0.0);
    return cloud_section(storm.sun.xyz,storm.receiver.z,storm.levels.w,curve);
}
fn section_centre()->vec3<f32>{
    let xz=storm.receiver.xy+0.5*storm.receiver.z;
    return frontal_position(vec3(xz.x,storm.receiver.w,xz.y),storm);
}

// Use the stationary point and discriminant for the far crossings,
// rationalising the root close to zero to preserve the upright ray.
fn deck_crossing(height:f32,slope:f32,curve:f32,root:f32)->f32{
    if slope>0.0 {return 2.0*height/(slope+root);}
    return (root-slope)/(2.0*curve);
}

// Return the sunward interval inside the deck's height range.
// The other branch, where it exists, lies behind the planet.
fn deck_segment(p:vec3<f32>,ray:vec3<f32>,curve:f32)->vec2<f32>{
    let edge=0.5*storm.receiver.z;
    let low=max(0.0,storm.minimum.y);
    let top=storm.levels.w;
    if curve<=0.0 {
        let minimum=vec3(storm.minimum.x,low,storm.minimum.z);
        let clip=box_interval(p-edge*ray,ray,minimum,
                              storm.minimum.xyz+storm.span.xyz,edge+storm.span.w);
        return clip-edge;
    }
    let slope=ray.y;
    let rad=slope*slope+4.0*curve*(top-p.y);
    if rad<=0.0 {return vec2(0.0);}
    let end=deck_crossing(top-p.y,slope,curve,sqrt(rad));
    var start=max(-edge,(-slope-sqrt(rad))/(2.0*curve));
    let cut=slope*slope+4.0*curve*(low-p.y);
    if cut>=0.0 {start=max(start,deck_crossing(low-p.y,slope,curve,sqrt(cut)));}
    return vec2(start,min(end,storm.span.w));
}

// Spend more of the steps close to the observer where the deck
// columns are close together. The two maps are inverses, with unit
// slope through zero. A zero coefficient gives uniform spacing.
fn deck_coord(t:f32,k:f32)->f32{
    return 2.0*t/(1.0+sqrt(1.0+4.0*k*abs(t)));
}
fn deck_distance(q:f32,k:f32)->f32{
    return q*(1.0+k*abs(q));
}

fn deck_shadow(uv:vec2<f32>)->vec3<f32>{
    if storm.sun.w<=0.0 {return vec3(0.0);}
    let section=deck_section();
    let coord=cloud_coord(uv);
    let u=(coord.x-0.5)*section.width;
    let v=coord.y*section.span-section.base;
    let c=section.slope.x;
    let s=section.slope.y;
    // Invert the projection at travel zero. The height above
    // the local surface along the ray is v*c + s*t + b*(r+c*t)².
    let r=-v*s;
    let xz=section_centre().xz+section.side*u+section.axis*r;
    let h=c*v+section.bend*r*r;
    let origin=vec3(xz.x,h,xz.y);
    let ray=vec3(storm.sun.x,s+2.0*section.bend*r*c,storm.sun.z);
    let curve=section.bend*c*c;
    let clip=deck_segment(origin,ray,curve);
    if clip.x>=clip.y {return vec3(0.0);}
    var count=select(40u,64u,storm.detail.w>=2.0);
    var k=0.0;
    if storm.overturn.w>0.0 {
        if storm.detail.w>2.0 {count=96u;}
        k=2.0/storm.overturn.w;
    }
    let end=deck_coord(clip.y,k);
    let delta=(end-deck_coord(clip.x,k))/f32(count);
    var last=clip.y;
    var moments=vec3(0.0);
    for(var i=0u;i<count && moments.x<12.0;i++){
        let next=deck_distance(end-f32(i+1u)*delta,k);
        let step=max(0.0,last-next);
        let p=along_ray(origin,ray,0.5*(last+next),curve);
        let sigma=coarse_sigma(textureSampleLevel(bank,linear_clamp,frontal_uv(p,storm),0.0).rgb);
        if sigma>0.0 {
            // At depth twelve retain only the sunward part of
            // the final segment. Integrate both moments over its
            // actual width, including the within-step variance.
            let width=min(step,(12.0-moments.x)/sigma);
            let z=(last-0.5*width)*CLOUD_TRAVEL;
            let w=width*CLOUD_TRAVEL;
            moments+=sigma*width*vec3(1.0,z,z*z+w*w/12.0);
        }
        last=next;
    }
    return moments*storm.sun.w;
}
