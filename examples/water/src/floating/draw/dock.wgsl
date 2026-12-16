fn grain_hash(q:vec2<f32>) -> f32 {
    var p=fract(vec3(q.xyx)*vec3(0.1031,0.1030,0.0973));
    p+=dot(p,p.yzx+33.33);
    return fract((p.x+p.y)*p.z);
}

fn grain_noise(p:vec2<f32>) -> f32 {
    let q=floor(p);
    let u=fract(p);
    let t=u*u*(3.0-2.0*u);
    return mix(mix(grain_hash(q),grain_hash(q+vec2(1.0,0.0)),t.x),
        mix(grain_hash(q+vec2(0.0,1.0)),grain_hash(q+1.0),t.x),t.y);
}

fn floating_colour(input: FloatingFragment) -> vec3<f32> {
    let p=input.world;
    let q=input.object_position;
    let v=normalize(view.camera_xyz_time.xyz-p);
    let l=light.direction_to_light.xyz;
    let norm=normalize(input.normal);
    var n=select(-norm,norm,dot(norm,v)>0.0);
    var base=input.colour;
    let vertical=abs(n.y)<0.6;
    let along=select(q.z,q.y,vertical);
    let cross_grain=select(q.x,q.z,vertical && abs(n.x)>abs(n.z));
    let coord=vec2(cross_grain,along);
    let knot=grain_noise(coord*vec2(13.0,2.7));
    let warped=coord+vec2((knot-0.5)*0.018,0.0);
    let fibres=grain_noise(warped*vec2(191.0,5.0));
    let flecks=grain_noise(warped*vec2(350.0,42.0));
    let pits=grain_noise(coord*131.2);
    let grain_phase=warped.x*491.0+fibres*3.1+sin(along*6.4+fibres*2.7);
    let fine=1.0-smoothstep(1.0,3.8,fwidth(grain_phase));
    let crease=(0.5+0.5*sin(grain_phase))*fine;
    let rough=(knot-0.5)*0.3+(fibres-0.5)*0.43+(flecks-0.5)*0.29-crease*0.18;
    let weather=grain_noise(q.xz*4.8+q.y*0.5);
    // A lower deck can be below the outside sea and still dry. Its
    // own mean waterline displaces the sea until the hold is flooded.
    let inside=input.wet_line>0. && all(abs(q.xz) <= vec2(1.53,0.73)) && q.y>=0.085;
    let above=q.y-input.wet_line;
    let hold_depth=select(-1.,max(0.,-above),inside);
    let damp=select(1.0-smoothstep(-0.02,0.24+weather*0.18,p.y),
        1.-smoothstep(-0.012,0.0,above),inside);
    var roughness=0.56;
    var metal=0.0;
    var occlusion=1.0;
    if base.r>base.g*1.65 && base.r<0.37 {
        let age=clamp(0.3+0.42*weather-knot*0.18,0.0,1.0);
        let grey=vec3(0.58,0.52,0.46)*base.r;
        base=mix(base,grey,age)*(0.94+rough);
        roughness=0.68-fibres*0.16;
        n=normalize(n+select(vec3(0.035*rough,0.0,0.14*rough),vec3(0.14*rough,0.0,0.035*rough),abs(n.x)<0.5));
        if !vertical {
            let separation=max(length(p.xz)-0.37,0.0);
            let pier=1.0-smoothstep(0.54,0.58,p.y);
            let foot=1.0-smoothstep(0.0,0.14,separation);
            occlusion*=1.0-pier*foot*0.68*smoothstep(0.51,0.545,p.y);
        }
    } else if (base.r>0.4 && base.g<0.3) || (base.r>0.04 && base.g<0.07) {
        metal=0.78;
        let patina=0.52*weather+0.25*pits+0.23*flecks;
        roughness=0.21+0.3*patina;
        base=mix(base,vec3(0.034,0.053,0.049),smoothstep(0.51,0.84,patina)*0.8);
        n=normalize(n+vec3(flecks-0.5,pits-0.5,knot-0.5)*0.065);
    }else{
        let chipped=smoothstep(0.73,0.98,knot*0.22+0.55*pits+0.23*weather);
        base=mix(base,vec3(0.088,0.061,0.03),chipped)*mix(0.88,1.14,pits);
        roughness=0.38+0.12*weather;
    }
    base *= 1.0-0.38*damp;
    roughness*=1.0-0.55*damp;
    let path=receiver_at(p,n,input.position,hold_depth);
    let sun=sun_irradiance(p)*path.factor;
    let direct=receiver_direct(base,metal,roughness,n,l,v,sun,p,path.depth);
    let indirect=indirect_radiance(base,metal,roughness,n,v,occlusion,p,input.position);
    return aerial_colour(direct+indirect,p,input.position)*scene_storage_scale();
}