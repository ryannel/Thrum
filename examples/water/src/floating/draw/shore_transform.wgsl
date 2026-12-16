// Static tree transforms are shared by the main view, mirror and Sun.
fn shore_rotation(turn:vec2<f32>,p:vec3<f32>)->vec3<f32> {
    return vec3(turn.x*p.x-turn.y*p.z,p.y,turn.y*p.x+turn.x*p.z);
}

fn shore_position(p:vec3<f32>,a:vec4<u32>,b:vec4<u32>,flags:u32)->vec3<f32> {
    if (flags&4u)==0u {return p;}
    let base=bitcast<vec4<f32>>(a);
    let turn=bitcast<vec2<f32>>(b.xy);
    return base.xyz+base.w*shore_rotation(turn,p);
}
