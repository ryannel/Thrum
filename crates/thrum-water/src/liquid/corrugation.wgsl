// Half-octaves of pressure on a moving water surface. Angular orders
// are integers so that the sheet closes with continuous slope.
struct JetDetail { label:vec2f, dx:vec2f, dy:vec2f, strength:vec2f, exposure:f32 }
fn jet_modes(q:JetDetail, m:vec4f, a:vec4f, phase:vec4f) -> vec3f {
    let k=sqrt(m*m+a*a);
    // Integral length is 0.07 inlet diameters. At each scale velocity
    // variance falls as k^(-2/3). The capillary restoring term adds
    // sigma k/rho to its denominator, giving a slope power tail k^(-10/3).
    let wave=0.14*k;
    let rate=pow(wave,vec4(2./3.));
    let we=q.strength.x;
    let response=(1.-exp(-q.strength.y*rate))*we/(we+wave*rate);
    // (2/3) d log k per band and the mean square of a sinusoid.
    // The first six inlet modes are already in the polygon. The
    // remaining share is the integral from order 6.5 to infinity
    // divided by that integral plus the six discrete weights.
    let amplitude=sqrt(.203*2.*.69314718/3.)*response;
    let d=m*q.dx.x+a*q.dx.y;
    let e=m*q.dy.x+a*q.dy.y;
    let shutter=a*q.exposure;
    let resolve=exp(-(d*d+e*e+shutter*shutter)/24.);
    let height=amplitude*resolve*cos(m*q.label.x+a*q.label.y+phase)/k;
    let tail=0.25*dot(amplitude*amplitude,1.-resolve*resolve);
    return vec3(dot(m,height),dot(a,height),tail);
}
fn jet_slope(q:JetDetail)->vec3f {
    if q.strength.x<=0. {return vec3(0.);}
    // Half-octaves starting at order 6.5. Round the angular
    // component of each golden-angle direction to an integer and
    // preserve its magnitude with the axial component.
    return jet_modes(q,vec4(3.,-10.,15.,-11.),vec4(7.12394,-4.416,-3.74194,18.89455),
                     vec4(0.,2.399963,4.799926,0.916704))
         + jet_modes(q,vec4(-6.,35.,-61.,58.),vec4(-30.33164,26.211,10.15054,-65.45278),
                     vec4(3.316668,5.716631,1.833408,4.233372));
}
fn jet_axis(normal:vec3f, delta:vec3f)->vec3f {
    let t=delta-normal*dot(normal,delta);
    let alternative=select(vec3(0.,-1.,0.),vec3(0.,0.,1.),abs(normal.y)>0.88);
    let fallback=alternative-normal*dot(normal,alternative);
    return normalize(select(fallback,t,dot(t,t)>1.e-12));
}
fn corrugated(n:vec3f,axis:vec3f,s:vec2f)->vec3f {
    return normalize(n-cross(axis,n)*s.x-axis*s.y);
}
