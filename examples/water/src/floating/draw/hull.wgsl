// Project a derivative in the object's planking coordinate into the
// tangent plane. Valid for either side of the boat, at any trim or heel.
fn plank_gradient(n:vec3<f32>,x:vec3<f32>,y:vec3<f32>,du:vec2<f32>)->vec3<f32>{
    let s=cross(y,n);
    let t=cross(n,x);
    let det=dot(x,s);
    return (s*du.x+t*du.y)*sign(det)/max(1.e-10,abs(det));
}

fn floating_colour(input: FloatingFragment) -> vec3<f32> {
    let p = input.world;
    let outward = normalize(input.normal);
    var n=outward;
    let l = light.direction_to_light.xyz;
    let v = normalize(view.camera_xyz_time.xyz - p);
    let path=receiver_sun(p,outward,input.position);
    let sun=sun_irradiance(p)*path.factor;
    let q = input.object_position;
    let metal = select(0.0, 0.96, input.colour.r < 0.0);
    let glass = input.colour.b < 0.0;
    var base = abs(input.colour);
    var joint = 0.0;
    var roughness = select(select(0.32, 0.215, metal > 0.0), 0.094, glass);
    let x=dpdx(p);
    let y=dpdy(p);
    let across=select(q.z,q.y,abs(n.y)<0.5);
    let du=vec2(dpdx(across),dpdy(across));
    let footprint=max(abs(du.x)+abs(du.y),0.00001);
    let curve=max(dot(dpdx(n),dpdx(n)),dot(dpdy(n),dpdy(n)));
    if metal == 0.0 && !glass {
        let wood = base.r > 0.19 && base.r < 0.4 && base.r > 2.0 * base.g;
        if wood {
            // Integrate a 3.8 mm caulk line across the pixel. At distance
            // the joint contributes its area fraction instead of blinking.
            let width=0.098;
            let board=across/width;
            let index=floor(board);
            let d=width*(fract(board+0.5)-0.5);
            let edge=abs(d);
            let radius=0.5*footprint;
            let overlap=clamp(0.0019+radius-edge,0.,min(0.0038,footprint));
            let average=smoothstep(width*0.5,width,footprint);
            let line=mix(overlap/footprint,0.0038/width,average);
            joint=line;
            let seed=sin(21.57*index+0.4);
            let wave=3.6*q.x+seed*3.8;
            let arc=2.2*sin(wave)+3.4*sin(0.61*wave+board);
            let figure=sin(33.*board+arc)+0.4*sin(74.*board+2.7*arc);
            let fibre=sin(153.*board+6.*arc+figure);
            let coarse=1.-smoothstep(0.004,0.013,footprint);
            let fine=1.-smoothstep(0.001,0.003,footprint);
            let grain=0.12*coarse*figure+0.16*fine*fibre;
            let tint=1.+grain+0.16*seed*(1.-average);
            base=mix(base*vec3(tint,0.87*tint,0.79*tint),vec3(0.008,0.006,0.004),line);
            // Rounded shoulders at the caulk and a fine variation in polish.
            // The two lips have opposite slopes. Integrate their signed
            // coverage over the footprint so a narrow wet joint cannot
            // flip its entire highlight as the pixel centre crosses it.
            let left=max(0.,min(-d+radius,0.004)-max(-d-radius,0.0019));
            let right=max(0.,min(d+radius,0.004)-max(d-radius,0.0019));
            let bevel=0.24*(right-left)*coarse/footprint;
            n=normalize(n-(bevel+0.071*grain)*plank_gradient(n,x,y,du));
            roughness=mix(0.285-0.12*grain,0.65,line);
        }
        // The long-lived damp band travels with the loaded waterline.
        // Immersion always wets the surface, even on a passing crest.
        let scuff=0.5+0.5*sin(61.*(q.x+q.z)+1.6*sin(23.*q.x)+2.7*sin(31.*q.y));
        let wet=select(1.-smoothstep(0.,0.19+0.08*scuff,q.y-input.wet_line),1.,path.depth>0.);
        base *= 1.0-0.24*wet;
        roughness *= 1.0-0.36*wet;
    }
    let rain=wet_local_material(input.body,q,joint,base,roughness,select(metal,1.0,glass));
    base=rain.rgb;
    roughness=rain.a;
    // Normal variation over thin polished rails broadens the GGX lobe
    // instead of producing isolated, arbitrarily hot pixels.
    let a=roughness*roughness;
    roughness=sqrt(sqrt(min(1.,a*a+min(0.025,curve/12.))));
    let direct=receiver_direct(base,metal,roughness,n,l,v,sun,p,path.depth);
    return opaque_radiance(receiver_vertex(input), base, metal, roughness, n, v, 1.,
        direct, vec3(0.), path.depth > 0.).rgb;
}
