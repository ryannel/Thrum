// A section normal to the sunlight. The coordinates transverse
// to the ray locate a texel. The third coordinate measures travel
// towards the Sun. All distances in the section are metres.
struct CloudSection {
    side: vec2<f32>,
    axis: vec2<f32>,
    slope: vec2<f32>,
    width: f32,
    base: f32,
    span: f32,
    bend: f32,
};

fn cloud_section(sun:vec3<f32>, width:f32, top:f32, bend:f32) -> CloudSection {
    let c=length(sun.xz);
    let s=sun.y;
    var axis=vec2(1.0,0.0);
    if c>1e-6 {axis=sun.xz/c;}
    let half_width=0.5*width;
    // Leave room for a ray across the entire patch, the drop
    // of the surface at its edge and a margin below the datum.
    let base=abs(s)*half_width+c*(bend*half_width*half_width+80.0);
    return CloudSection(vec2(-axis.y,axis.x),axis,vec2(c,s),
                        width,base,2.0*base+c*top,bend);
}

// A fourfold increase in linear resolution around the centre.
// Match the inverse in the shadow producer at every texel centre.
const CLOUD_CENTRE=0.25;
fn cloud_uv(coord:vec2<f32>)->vec2<f32>{
    let d=2.0*coord-1.0;
    return 0.5+0.5*d/(CLOUD_CENTRE+(1.0-CLOUD_CENTRE)*abs(d));
}
fn cloud_coord(uv:vec2<f32>)->vec2<f32>{
    let d=2.0*uv-1.0;
    return 0.5+0.5*CLOUD_CENTRE*d/(1.0-(1.0-CLOUD_CENTRE)*abs(d));
}

fn cloud_project(section:CloudSection,p:vec3<f32>)->vec3<f32>{
    let r=dot(p.xz,section.axis);
    let h=p.y-section.bend*r*r;
    let u=dot(p.xz,section.side);
    let v=h*section.slope.x-r*section.slope.y;
    let t=dot(vec2(r,h),section.slope);
    return vec3(0.5+u/section.width,(v+section.base)/section.span,t);
}

// Store travel in 10 km units. A path of depth 12 extending to
// 300 km then has a second moment of at most 10,800 in fp16.
const CLOUD_TRAVEL=0.0001;
fn cloud_remaining(moments:vec3<f32>,travel:f32)->f32{
    let mass=max(1e-7,moments.x);
    let centre=moments.y/mass;
    let variance=max(1e-8,moments.z/mass-centre*centre);
    // A uniform interval of width L has variance L² / 12.
    let above=saturate(0.5+(centre-travel*CLOUD_TRAVEL)*inverseSqrt(12.0*variance));
    return moments.x*above;
}
