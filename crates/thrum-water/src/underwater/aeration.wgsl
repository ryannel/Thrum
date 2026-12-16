// An unresolved patch of turbulent air has a variable concentration.
// Use a positive field with mean near one, carried upwards by bubble rise.
// Blend horizontal and vertical cuts so no axis stretches the cloud.
fn cloud_structure(point:vec3<f32>, depth:f32)->vec2<f32>{
    let q=point/AIR_SCALE;
    let broad=foam_noise(q.xy+q.z*vec2(-0.49,0.87));
    let middle=foam_noise(4.*q.yz+vec2(q.x*4.,broad));
    let fine=foam_noise(16.*q.xz+vec2(middle,q.y*16.));
    let eddy=foam_noise(64.*q.yx+vec2(fine,-q.z*64.));
    // A small eddy can block the eye without shading the entire column
    // above it. Average each scale towards its mean over the Sun path.
    let pattern=2.*vec4(broad,middle,fine,eddy);
    let extent=vec4(1.,4.,16.,64.)*(depth/AIR_SCALE);
    let vertical=mix(vec4(1.),pattern,1./(1.+extent));
    return vec2(16.*broad*middle*fine*eddy,vertical.x*vertical.y*vertical.z*vertical.w);
}

// Resolve the closest air interfaces. The remainder is already in
// the transport coefficient. The radius follows the air volume in
// the cell. Dense, multiply scattered water loses directional contrast.
fn bubble_seed(cell:vec3<i32>)->vec3<f32>{
    var h=bitcast<vec3<u32>>(cell);
    h=h*1664525u+vec3(1013904223u);
    h+=h.yzx*h.zxy;
    h^=h>>vec3(16u);
    h+=h.yzx*h.zxy;
    return vec3<f32>(h>>vec3(8u))*(1./16777216.);
}

fn bubble_light(background:vec3<f32>, at:vec3<f32>, ray:vec3<f32>,
                   metres:f32, void_fraction:f32)->vec3<f32>{
    let near=view_aux.near_far.x;
    if water.overlay.w<3u || void_fraction<1e-6 || metres<=0. {return background;}
    let cell=4.*AIR_RADIUS;
    let limit=metres/cell;
    let basis=mat3x3(vec3(2.,-2.,1.),vec3(1.,2.,2.),vec3(-2.,-1.,2.))*(1./3.);
    let start=transpose(basis)*at/cell;
    let direction=transpose(basis)*ray;
    let stride=select(vec3(-1),vec3(1),direction>=vec3(0.));
    let delta=1./max(abs(direction),vec3(1e-7));
    let base=floor(start);
    let point=fract(start);
    var face=select(point,1.-point,direction>=vec3(0.))*delta;
    var index=vec3(0);
    let max_radius=min(0.25,pow(3.*void_fraction/(4.*3.14159265),1./3.));
    let kd=optics.downwelling_mirror.y;
    let angular=min(0.75,sqrt(3.*kd/max(0.0001,kd+AIR_OPACITY*void_fraction/0.12)));
    // Keep an unresolved sphere in the bulk medium.
    let projection=view.view_proj;
    let scale=length(vec3(projection[0].y,projection[1].y,projection[2].y));
    let support=max_radius*cell*0.5*scale*view_aux.viewport_inv_viewport.y/near;
    if support<0.25 {return background;}
    for(var i=0u;i<16u;i++){
        let seed=bubble_seed(vec3<i32>(base)+index);
        let radius=max_radius*(0.4+0.6*fract(dot(seed,vec3(7.,23.,11.))));
        let centre=vec3<f32>(index)+seed-point;
        let t=dot(centre,direction);
        let perp=centre-t*direction;
        let h2=radius*radius-dot(perp,perp);
        if h2>0. {
            let h=sqrt(h2);
            let d=t-h;
            if d>0. && d<limit {
                let n=basis*((-perp-h*direction)/radius);
                let reflected=reflect(ray,n);
                let in_air=refract(ray,n,1.333);
                var light=reflected;
                let c=-dot(in_air,n);
                if c>0.0{
                    let outside=refract(in_air,-(n+2.*c*in_air),1./1.333);
                    light=mix(outside,reflected,interface_fresnel(h/radius,c));
                }
                // The diffuse incident field is brighter above. Deflect
                // the observed radiance at both sides of the bubble.
                let contrast=(1.+angular*light.y)/(1.+angular*ray.y);
                let edge=smoothstep(0.,1.,support*h2/(radius*radius));
                let visible=smoothstep(0.,1.,min(d,limit-d))*smoothstep(0.25,1.0,support);
                let weight=edge*visible*(1.-smoothstep(8.,16.,f32(i)));
                return mix(background,background*contrast,weight);
            }
        }
        let next=min(face.x,min(face.y,face.z));
        if next>=limit {break;}
        let crossed=face<=vec3(next);
        index+=select(vec3(0),stride,crossed);
        face+=select(vec3(0.),delta,crossed);
    }
    return background;
}

fn entrained_path(clear:vec3<f32>, incident:vec3<f32>, ray:vec3<f32>,
                   metres:f32, eye:LensPoint, far_depth:f32)->vec3<f32> {
    // The wet segment starts on the submitted lens. A tenth of a metre
    // behind it can contain several attenuation lengths, or only air.
    let through=metres-distance(eye.point,view.camera_xyz_time.xyz);
    let length_m=min(through,8.0*AIR_SCALE);
    if length_m<=0.0 {return clear;}
    let near_depth=max(0.,eye.signed_depth);
    let slope=(far_depth-near_depth)/through;
    let cut=AIR_SCALE*(8.0/255.0);
    let camera=eye.point;
    let delta=0.027*foam_settings.time_wind.zw*foam_settings.hold.x;
    let fraction=air_fraction(foam_settings.hold.x);
    let alpha=foam_settings.time_wind.y;
    let velocity=vec3(0.027*foam_settings.time_wind.z,AIR_RISE,0.027*foam_settings.time_wind.w);
    let at=camera-velocity*foam_settings.hold.y;
    var scatter=vec3(0.);
    var air=0.;
    var visible=1.0;
    var start=0.0;
    // Spend more samples near the eye where the optical path can be
    // short. Stay well inside the near foam grid. The stock is read
    // in the same world coordinates in both endpoint windows.
    for(var i=1u;i<=8u;i++){
        let end=min(length_m,cut*f32((1u<<i)-1u));
        let t=0.5*(start+end);
        let point=camera.xz+ray.xz*t-delta;
        let a=foam_level(point,0u,0u).x;
        let b=foam_level(point,1u,0u).x;
        let column=mix(a,b,alpha)*fraction;
        if column<=0.0 {
            if end>=length_m {break;}
            start=end;
            continue;
        }
        let depth=max(0.0,near_depth+slope*t);
        let concentration=cloud_structure(at+ray*t,depth);
        let density=bubble_transport(depth,column*concentration.x);
        if i==1u {air=density*0.12/AIR_OPACITY;}
        let transmission=exp(-density*(end-start));
        let illumination=cloud_light(depth,column*concentration.y,optics.downwelling_mirror.xyz);
        scatter+=visible*(1.0-transmission)*illumination*exp(-optics.extinction_sight.xyz*t);
        visible*=transmission;
        if end>=length_m || visible<0.001 {break;}
        start=end;
    }
    let bulk=visible*clear + scatter*incident/3.14159265;
    return bubble_light(bulk,at,ray,through,air);
}
