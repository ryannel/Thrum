// The main view, mirror and Sun use the same plant poses.
fn shore_rotation(turn:vec2<f32>,p:vec3<f32>)->vec3<f32> {
    return vec3(turn.x*p.x-turn.y*p.z,p.y,turn.y*p.x+turn.x*p.z);
}

// Integrate a small rotation proportional to height. Both displacement
// and slope vanish at the root. Shorten the vertical projection as the
// blade bends to keep its length through the swing.
fn shore_bend(y:f32, bend:vec2<f32>)->vec3<f32> {
    let d=bend*y;
    return vec3(0.5*d.x,-dot(d,d)/6.,0.5*d.y)*y;
}

fn shore_position(p:vec3<f32>,a:vec4<u32>,b:vec4<u32>,bend:vec2<f32>,flags:u32)->vec3<f32> {
    if (flags&4u)==0u {return p;}
    let base=bitcast<vec4<f32>>(a);
    let turn=bitcast<vec2<f32>>(b.xy);
    var stem=shore_rotation(turn,p);
    if (flags&8u)!=0u {stem+=shore_bend(p.y,bend);}
    return base.xyz+base.w*stem;
}
