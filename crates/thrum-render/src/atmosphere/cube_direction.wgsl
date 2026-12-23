fn cube_direction(face: u32, uv: vec2<f32>) -> vec3<f32> {
    let q=2.0*uv-1.0;
    var direction=vec3(0.0);
    switch face {
        case 0u: { direction=vec3(1.0,-q.y,-q.x); }
        case 1u: { direction=vec3(-1.0,-q.y,q.x); }
        case 2u: { direction=vec3(q.x,1.0,q.y); }
        case 3u: { direction=vec3(q.x,-1.0,-q.y); }
        case 4u: { direction=vec3(q.x,-q.y,1.0); }
        default: { direction=vec3(-q.x,-q.y,-1.0); }
    }
    return normalize(direction);
}
