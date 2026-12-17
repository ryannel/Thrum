fn box_interval(origin:vec3<f32>,ray:vec3<f32>,lo:vec3<f32>,hi:vec3<f32>,limit:f32) -> vec2<f32> {
    // Limit a parallel ray's reciprocal without a NaN on a box face.
    let inv=select(vec3(-1.0),vec3(1.0),ray>=vec3(0.0))/max(abs(ray),vec3(1e-7));
    let a=(lo-origin)*inv;
    let b=(hi-origin)*inv;
    let enter=min(a,b);
    let leave=max(a,b);
    return vec2(max(0.0,max(enter.x,max(enter.y,enter.z))),min(limit,min(leave.x,min(leave.y,leave.z))));
}

// Use the stationary point and discriminant for the far crossings,
// rationalising the root close to zero to preserve the upright ray.
fn deck_crossing(height:f32,slope:f32,curve:f32,root:f32)->f32{
    if slope>0.0 {return 2.0*height/(slope+root);}
    return (root-slope)/(2.0*curve);
}

// Height along a ray is y+s*t+b*t². Close to the horizon the
// curvature can be the only way up into a deck above the camera.
// For downward views the two crossings may enclose a clear interval.
// Keep both sides of the tangent so a later bank remains visible.
fn curved_slab(h:vec2<f32>,s:f32,b:f32,limit:f32)->vec2<f32>{
    let d=s*s+4.0*b*h.y;
    if d<=0.0 || (h.y<=0.0 && s>=0.0) {return vec2(0.0);}
    let root=sqrt(d);
    var start=0.0;
    if h.x>0.0 {
        start=deck_crossing(h.x,s,b,sqrt(s*s+4.0*b*h.x));
    } else if s<0.0 {
        if h.y<0.0 {start=-2.0*h.y/(root-s);}
        // If the second crossing is out of range, stop at the first
        // exit. A steep descent can otherwise spread a few kilometres
        // of samples across the full 300 km budget.
        let bottom=s*s+4.0*b*h.x;
        if bottom>0.0 && 2.0*b*limit+s<=sqrt(bottom) {
            return vec2(start,min(limit,-2.0*h.x/(sqrt(bottom)-s)));
        }
    }
    return vec2(start,min(limit,deck_crossing(h.y,s,b,root)));
}
fn clip_front(origin:vec3<f32>, ray:vec3<f32>, lo:vec3<f32>, hi:vec3<f32>, bend:f32, limit:f32)->vec2<f32>{
    if bend<=0.0 {return box_interval(origin,ray,lo,hi,limit);}
    let inv=select(vec2(-1.0),vec2(1.0),ray.xz>=vec2(0.0))/max(abs(ray.xz),vec2(1e-7));
    let a=(lo.xz-origin.xz)*inv;
    let b=(hi.xz-origin.xz)*inv;
    let enter=min(a,b);
    let leave=max(a,b);
    let end=min(limit,min(leave.x,leave.y));
    let height=curved_slab(vec2(lo.y,hi.y)-origin.y,ray.y,bend,end);
    return vec2(max(height.x,max(enter.x,enter.y)),height.y);
}
