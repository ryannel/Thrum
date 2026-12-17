// A section through a deck stores how extinction varies along
// each solar ray. This locates the dense part of a roll between
// fixed height samples. Extensive decks can cross several rolls.
fn deck_section() -> CloudSection {
    let curve=select(0.0,PLANET_BEND,storm.overturn.w>0.0);
    return cloud_section(storm.sun.xyz,storm.receiver.z,storm.levels.w,curve,-storm.levels.x);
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

fn deposit_segment(moments:vec4<f32>,edge:f32,width:f32,sigma:f32)->vec4<f32>{
    if sigma<=0.0 {return moments;}
    // Integrate the uniform portion of this step before the depth
    // limit, including its contribution to variance and skew.
    let used=min(width,(12.0-moments.x)/sigma);
    let z=(edge-0.5*used)*CLOUD_TRAVEL;
    let w=used*CLOUD_TRAVEL;
    return moments+sigma*used*vec4(1.0,z,z*z+w*w/12.0,z*(z*z+w*w/4.0));
}

// A finite deep field and the surrounding mixed layer can leave a
// gap on the ray. Skip it before distributing steps over the union.
// Travel is relative to the section, including the side behind it.
fn mixed_shadow(origin:vec3<f32>,ray:vec3<f32>,count:u32)->vec4<f32>{
    let before=0.5*storm.receiver.z;
    let start=origin-before*ray;
    let hit=intervals(start,ray,storm,storm.span.w+before)-before;
    let gap=max(0.0,hit.w-hit.z);
    let span=hit.y-hit.x-gap;
    let stride=span/f32(count);
    // On a long grazing ray the nominal stride can jump clear
    // over a shallow head. Approach the horizontal voxel spacing,
    // with an upper bound on the extra work.
    let cell=storm.overturn.x/f32(textureDimensions(air_mass).x);
    var step=max(stride/2.0,min(stride,cell));
    if storm.minimum.w==0.0 {
        // A thin layer alone can occupy just sixteen rows.
        // Two samples per crossed voxel resolve the denser
        // of the horizontal and vertical lattice directions.
        let dy=abs(ray.y)*storm.air.w*f32(textureDimensions(air_mass).y);
        let inv=max(length(ray.xz)/cell,dy);
        step=max(step,0.5/inv);
    }
    var moments=vec4(0.0);
    for(var i=0u;i<count*2u && step>0.0 && moments.x<12.0;i++){
        let at=hit.y-gap-f32(i)*step;
        let width=min(step,at-hit.x);
        if width<=0.0 {break;}
        let centre=at-0.5*width;
        let distance=select(centre,centre+gap,centre>=hit.z);
        let sigma=field_sigma(origin+ray*distance);
        moments=deposit_segment(moments,distance+0.5*width,width,sigma);
    }
    // A separate ice layer must not bridge the clear air above
    // a thermal. Retain its own depth in the remaining channel.
    let ice=ice_shadow(start,4u+2u*u32(storm.detail.w),before);
    return vec4(moments.rgb,ice);
}

fn section_shadow(uv:vec2<f32>)->vec4<f32>{
    if storm.sun.w<=0.0 {return vec4(0.0);}
    let section=deck_section();
    let coord=cloud_coord(section,uv);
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
    var count=select(40u,64u,storm.detail.w>=2.0);
    if storm.levels.x<0.0 {
        if storm.detail.w>2.0 {count=96u;}
        return mixed_shadow(origin,ray,count)*storm.sun.w;
    }
    let clip=deck_segment(origin,ray,curve);
    if clip.x>=clip.y {return vec4(0.0);}
    var k=0.0;
    if storm.overturn.w>0.0 {
        if storm.detail.w>2.0 {count=96u;}
        k=2.0/storm.overturn.w;
    }
    let end=deck_coord(clip.y,k);
    let delta=(end-deck_coord(clip.x,k))/f32(count);
    var last=clip.y;
    var moments=vec4(0.0);
    var anchor=0.0;
    for(var i=0u;i<count && moments.x<12.0;i++){
        let next=deck_distance(end-f32(i+1u)*delta,k);
        let step=max(0.0,last-next);
        let p=along_ray(origin,ray,0.5*(last+next),curve);
        let sigma=coarse_sigma(textureSampleLevel(bank,linear_clamp,frontal_uv(p,storm),0.0).rgb);
        // Shift to the first non-empty interval. A small distant
        // bank can otherwise lose its third moment to cancellation.
        if k>0.0 && moments.x==0.0 && sigma>0.0 {anchor=last;}
        moments=deposit_segment(moments,last-anchor,step,sigma);
        last=next;
    }
    // Retain a continuous interval for local decks such as fog.
    if k==0.0 {return vec4(moments.rgb*storm.sun.w,0.0);}
    let centre=moments.y/max(1e-7,moments.x);
    let variance=max(0.0,moments.z-centre*moments.y);
    let third=moments.w-centre*(3.0*variance+centre*moments.y);
    // The third central moment divided by variance is a signed
    // distance bounded by the length of the path. Store the ratio
    // weighted by optical depth, in the same units as the first.
    let limit=(storm.span.w+0.5*storm.receiver.z)*CLOUD_TRAVEL;
    let shift=clamp(third/max(1e-10,variance),-limit,limit);
    let t=anchor*CLOUD_TRAVEL;
    moments.w=moments.x*shift;
    moments.z+=t*(2.0*moments.y+t*moments.x);
    moments.y+=t*moments.x;
    return moments*storm.sun.w;
}
