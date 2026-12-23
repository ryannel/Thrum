// The box a lamp's own body fills, as three axes from the lamp's place. Each is scaled so that its
// product with an offset is one at the face it points at, so this is one on the box, less inside
// it, and always zero for a point.
fn lamp_body_depth(axes: mat3x3<f32>, offset: vec3<f32>) -> f32 {
    let faces = abs(offset*axes);
    return max(max(faces.x,faces.y),faces.z);
}

// How far a ray from the lamp runs before it is clear of the lamp's own body. A ray that starts
// there meets what stands close beside a long body, and never the body itself.
fn lamp_body_exit(axes: mat3x3<f32>, direction: vec3<f32>) -> f32 {
    let depth = lamp_body_depth(axes,direction);
    return select(0.0,1.002/max(depth,1e-6)+0.0005,depth > 0.0);
}
