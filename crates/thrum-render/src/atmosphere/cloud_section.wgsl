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
    pivot: vec2<f32>,
    spread: vec2<f32>,
    lower: vec2<f32>,
    extent: vec2<f32>,
};

fn cloud_section(sun:vec3<f32>, width:f32, top:f32, bend:f32, focus:f32) -> CloudSection {
    let c=length(sun.xz);
    let s=sun.y;
    var axis=vec2(1.0,0.0);
    if c>1e-6 {axis=sun.xz/c;}
    let half_width=0.5*width;
    // Leave room for a ray across the entire patch, the drop
    // of the surface at its edge and a margin below the datum.
    let base=abs(s)*half_width+c*(bend*half_width*half_width+80.0);
    let span=2.0*base+c*top;
    // A tall field needs more samples around the lower, mixed
    // layer. Shift only the vertical focus. Keep both ends fixed.
    let mixed=focus>0.0;
    let pivot=vec2(0.5,select(0.5,(base+c*focus)/span,mixed));
    let spread=vec2(1.0/6.0,select(1.0/6.0,0.125,mixed));
    let lower=pivot/(pivot+spread);
    let extent=lower+(1.0-pivot)/(1.0-pivot+spread);
    return CloudSection(vec2(-axis.y,axis.x),axis,vec2(c,s),
                        width,base,span,bend,pivot,spread,lower,extent);
}

// Normalise d/(a+|d|) over the section. A symmetric axis with
// a=1/6 has four times the average resolution at its centre.
fn cloud_uv(section:CloudSection,coord:vec2<f32>)->vec2<f32>{
    let d=coord-section.pivot;
    return (section.lower+d/(section.spread+abs(d)))/section.extent;
}
fn cloud_coord(section:CloudSection,uv:vec2<f32>)->vec2<f32>{
    let d=uv*section.extent-section.lower;
    return section.pivot+section.spread*d/(1.0-abs(d));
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

fn cloud_layer(m:vec4<f32>,travel:f32)->f32{
    if m.x<=0.0 {return 0.;}
    let mass=max(1e-7,m.x);
    let centre=m.y/mass;
    let var_t=max(1e-8,m.z/mass-centre*centre);
    let dx=centre-travel*CLOUD_TRAVEL;
    let skew=m.w/mass;
    // Each slab lies within 2 standard deviations plus 4/3
    // of the asymmetry from the mean. Receivers outside this
    // bound see the entire path or none of it.
    let outside=abs(dx)-(4.0/3.0)*abs(skew);
    if outside>0.0 && outside*outside>4.0*var_t {
        return select(0.0,m.x,dx>0.0);
    }
    // A symmetric interval splits into two touching halves,
    // each with 1/4 of its variance. Asymmetry opens the gap.
    let fraction=0.25*var_t/(var_t+skew*skew);
    let width2=max(1e-8,12.0*fraction*var_t);
    // Remove the shared within-slab variance. Match mean,
    // residual variance and the third central moment with two
    // point masses. The centres are mean + diff ± gap.
    let diff=0.5*skew/(1.0-fraction);
    let gap=sqrt(diff*diff+(1.0-fraction)*var_t);
    let split=0.5-0.5*diff/gap;
    let front=saturate(vec2f(0.5)+(vec2f(dx+diff)+vec2(-gap,gap))*inverseSqrt(width2));
    return m.x*mix(front.x,front.y,split);
}
