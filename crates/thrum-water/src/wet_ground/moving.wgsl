// The same stores serve both the body-local custom draw and world-space
// cooked draws. The index is prepared once. Poses and stores update together.
fn moving_fetch(address:u32)->vec4f {
    let width=textureDimensions(wetness_field).x;
    return textureLoad(wetness_field,vec2i(i32(address%width),i32(address/width)),0);
}

fn moving_address(start:u32,local:vec3f)->vec2u {
    let grid=moving_fetch(start+2u);
    let extent=moving_fetch(start+3u);
    let q=floor((local-grid.xyz)*grid.w);
    if any(q<vec3f(0.0)) || any(q>=extent.xyz) { return vec2u(0u); }
    let offset=(q.z*extent.y+q.y)*extent.x+q.x;
    return vec2u(moving_fetch(u32(extent.w+offset)).xy);
}

fn moving_finish(index:vec2u,detail:f32,base:vec3f,roughness:f32,metalness:f32)->vec4f {
    var film=moving_fetch(index.x);
    if detail>0.0 && index.x!=index.y {
        film=mix(film,moving_fetch(index.y),clamp(detail,0.0,1.0));
    }
    let weight=film.x*(1.0-metalness);
    let p=clamp(film.y,0.0,0.99);
    let dark=0.98*(1.0-p)*base/max(vec3f(0.01),vec3f(1.0)-p*base);
    return vec4f(mix(base,dark,weight),mix(roughness,min(roughness,film.z),film.w));
}

fn wet_local_material(body:u32,p:vec3f,detail:f32,base:vec3f,roughness:f32,metalness:f32)->vec4f {
    let dry=vec4f(base,roughness);
    if body>=u32(moving_fetch(0u).x){return dry;}
    let start=1u+4u*body;
    if moving_fetch(start).w==0.0 {return dry;}
    let index=moving_address(start,p);
    if index.x==0u {return dry;}
    return moving_finish(index,detail,base,roughness,metalness);
}

fn wet_material(p:vec3f,_normal:vec3f,base:vec3f,roughness:f32,metalness:f32)->vec4f {
    let count=u32(moving_fetch(0u).x);
    for(var body=0u;body<count;body+=1u){
        let start=1u+4u*body;
        let origin=moving_fetch(start);
        if origin.w==0.0 {continue;}
        let d=p-origin.xyz;
        let q=moving_fetch(start+1u);
        let a=2.0*cross(q.xyz,d);
        let local=d+q.w*a+cross(q.xyz,a);
        let index=moving_address(start,local);
        if index.x!=0u {return moving_finish(index,0.0,base,roughness,metalness);}
    }
    return vec4f(base,roughness);
}
