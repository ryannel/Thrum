// The third coordinate is phase, with the incident crest's alongshore
// delay. Grid distances use cell widths. Transform derivatives back
// to world space before reflecting a ray or applying Snell's law.
struct Hollow {
    point:vec3<f32>, // corrected on the solved boundary
    support:f32,
    axis:vec2<f32>,
    shear:f32,
    cell:f32,
}
struct Wall {
    normal:vec3<f32>,
    travel:f32,
    weight:f32,
}

fn inside_chart(p:vec3<f32>)->bool {
    return all(p>=vec3(0.)) && all(p<vec3(96.,48.,64.));
}

fn edge_weight(p:vec3<f32>)->f32 {
    let edge=min(p,vec3(96.,48.,64.)-p);
    return smoothstep(0.,4.,min(edge.x,min(edge.y,edge.z)));
}

fn section_point(h:Hollow,d:vec3<f32>)->vec3<f32> {
    return vec3(dot(d.xz,h.axis),d.y,h.shear*dot(d.xz,vec2(-h.axis.y,h.axis.x)));
}

fn cavity_interpolate(h:Hollow,p:vec3<f32>,k:mat2x4<f32>)->vec4<f32> {
    let f=fract(p);
    let slice=mix(k[0],k[1],f.z);
    let horizontal=mix(slice.xz,slice.yw,f.x);
    let vertical=mix(slice.xy,slice.zw,f.y);
    let diff=k[1]-k[0];
    let dt=mix(mix(diff.x,diff.y,f.x),mix(diff.z,diff.w,f.x),f.y);
    let across=vertical.y-vertical.x;
    let rise=horizontal.y-horizontal.x;
    let xz=h.axis*across+vec2(-h.axis.y,h.axis.x)*(h.shear*dt);
    return vec4(xz.x,rise,xz.y,mix(horizontal.x,horizontal.y,f.y));
}

fn cavity_distance(h:Hollow,p:vec3<f32>)->vec4<f32> {
    return cavity_interpolate(h,p,cavity_read(vec3<u32>(p)));
}

fn hollow_at(world:vec3<f32>,normal:vec3<f32>)->Hollow {
    var h:Hollow;
    if CAVITY_NODES==0u {return h;}
    let centre=water.cavity[0];
    let phase=water.cavity[1];
    let delta=world-centre.xyz;
    h.axis=vec2(water.long_covariance[2].w,water.long_covariance[3].w);
    h.shear=phase.y*centre.w;
    h.cell=centre.w;
    var p=section_point(h,delta/h.cell);
    let delay=cavity_delay(dot(delta.xz,vec2(-h.axis.y,h.axis.x)));
    p.z-=phase.z*delay.x;
    h.shear-=phase.z*delay.y*h.cell;
    p.z=fract((p.z+phase.x)/phase.z+0.5)*phase.z-0.5*phase.z;
    p+=vec3(48.,16.,32.);
    if !inside_chart(p) {return h;}
    let field=cavity_distance(h,p);
    // The distance is measured in a vertical transect. Project the
    // continuous drawn normal onto it to convert that separation to
    // world-normal metres. Dividing by a trilinear cell gradient instead
    // jumps on each cell wall and is singular between two close sheets.
    let section=vec2(dot(normal.xz,h.axis),normal.y);
    let offset=field.w*length(section);
    h.point=p-section_point(h,normal*offset);
    h.support=min(edge_weight(p),edge_weight(h.point))*(1.-smoothstep(0.5,2.5,abs(offset)));
    return h;
}

fn first_wall(h:Hollow,dir:vec3<f32>,side:f32)->Wall {
    var hit:Wall;
    if h.support==0. {return hit;}
    let velocity=section_point(h,dir);
    var t=0.55;
    var last=0.;
    var step=0.;
    for(var i=0u;i<20u;i++) {
        let p=h.point+t*velocity;
        if !inside_chart(p) {break;}
        let d=cavity_distance(h,p);
        let separation=d.w*side;
        if separation<=0. {
            if i==0u {break;}
            let at=t-step*clamp(-separation/max(last-separation,1e-6),0.,1.);
            let q=h.point+at*velocity;
            let surface=cavity_distance(h,q);
            let scale=length(surface.xyz);
            hit.normal=surface.xyz/max(scale,1e-6);
            hit.travel=at*h.cell;
            hit.weight=h.support*edge_weight(q)*smoothstep(0.2,0.7,scale);
            return hit;
        }
        last=separation;
        step=max(0.23,0.84*separation/max(1.,length(d.xyz)));
        t+=step;
    }
    return hit;
}

// View the sky through a second, rough water/air boundary. The cosine
// along the exiting ray varies with the slope in the incidence plane.
// Average the part of its distribution that can escape. Approaching
// the critical angle must not switch an entire pixel between air and water.
fn escape_cone(ray:vec3<f32>,normal:vec3<f32>,variance:f32)->vec4<f32> {
    let c=clamp(dot(ray,normal),0.,1.);
    let critical=sqrt(1.-1./(1.333*1.333));
    let sigma=sqrt(max(1.e-7,variance*(1.-c*c)));
    let q=(c-critical)/sigma;
    if q <= -3.5 {return vec4(0.);}
    let open=0.5*(1.+sign(q)*sqrt(1.-exp(-0.63661977*q*q)));
    // Conditional mean cosine in the part of the footprint above critical.
    let mean=min(1.,max(critical,c+sigma*0.39894228*exp(-0.5*q*q)/max(1e-5,open)));
    let tangent=normal-c*ray;
    let m=mean*ray+tangent*sqrt(max(0.,1.-mean*mean)/max(1.e-8,dot(tangent,tangent)));
    let air=sqrt(max(0.,1.-1.333*1.333*(1.-mean*mean)));
    let outgoing=1.333*ray+(air-1.333*mean)*m;
    return vec4(outgoing,open*(1.-water_fresnel(air))*smoothstep(0.,sigma,outgoing.y));
}

// Invert Snell to find the microfacet which redirects the incident Sun
// to the viewing ray in water. Its projected density is converted from
// facet solid angle to solar solid angle. The two radiance-index factors
// at entry and exit cancel when both endpoints are in air.
fn through_sun(ray:vec3<f32>,normal:vec3<f32>,sun:vec3<f32>,variance:f32)->f32 {
    let h=1.333*ray-sun;
    let d=dot(h,h);
    let m=h*inverseSqrt(d);
    let lit=dot(m,sun);
    let faced=dot(m,normal);
    if lit<=0. || faced<=0. || dot(sun,normal)<=0. {return 0.;}
    let radius=water.long_covariance[5].w;
    let spread=max(1e-6,variance+0.25*radius*radius/d);
    let f2=faced*faced;
    let q=(1.-f2)/f2;
    if q>32.*spread {return 0.;}
    let density=exp(-0.5*q/spread)/(6.283185307*spread*f2*f2);
    return (1.-water_fresnel(lit))*density*dot(m,ray)*lit/(d*max(0.001,dot(normal,ray)));
}

// The first reflected ray can terminate on the trough, the wall or
// the underside of the lip. Reflect the sky and solar disc there using
// the integrated unresolved wind spectrum of that more distant patch.
// Bubble volume and the two age classes are read at that actual hit.
fn across_hollow(world:vec3<f32>,ray:vec3<f32>,wall:Wall,level:f32,variance:f32,
        sun:vec3<f32>,beam:vec3<f32>,incident:vec3<f32>)->vec3<f32> {
    let n=wall.normal;
    let eye=-ray;
    let r=reflect(ray,n);
    let point=world+ray*wall.travel;
    let cosine=max(0.,dot(n,eye));
    let rho=water_fresnel(cosine);
    let water_light=incident*water.scatter.rgb/3.14159265;
    let from_sky=environment_sky_radiance(normalize(vec3(r.x,max(0.001,r.y),r.z)));
    var reflected=mix(water_light,from_sky,smoothstep(-0.15,0.15,r.y));
    let lit=max(0.,dot(n,sun));
    var glitter=0.;
    if lit>0. {
        let reference=select(vec3(0.,1.,0.),vec3(1.,0.,0.),abs(n.y)>0.75);
        let x=normalize(cross(n,reference));
        let local=transpose(mat3x3(x,n,cross(x,n)));
        glitter=solar_glitter(vec2(0.),vec3(variance,0.,variance),
            local*eye,local*sun,water.long_covariance[5].w);
    }
    let stocks=opposing_foam(point,level);
    let bubbles=incident*vec3(0.18,0.41,0.44)/3.14159265;
    let film=(environment_diffuse(n)+beam*lit)*froth(stocks.z);
    let body=mix(water_light,bubbles,stocks.x);
    let wet=mix(body,reflected,rho)+beam*min(48.,glitter);
    return mix(wet,film,stocks.y);
}
