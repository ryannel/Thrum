// Match SurfSheet::arrival. The centre of the measured transect keeps
// the incident clock. Return relative delay in cycles and its derivatives
// across the shore and in time. Phases have already been reduced in f64.
fn inlet_shift(m:array<vec4<f32>,4>, side:f32, dt:f32)->vec3<f32>{
    if m[3].x == 0. {return vec3(0.);}
    let centre=m[2]-dt*m[1];
    let local=centre+side*m[0];
    let weights=m[3]/6.28318530718;
    let c=cos(local);
    return vec3(dot(weights,sin(local)-sin(centre)),dot(weights,m[0]*c),
        dot(weights,m[1]*(cos(centre)-c)));
}
