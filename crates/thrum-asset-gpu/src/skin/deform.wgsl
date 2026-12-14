// One joint entry contains current and submitted history transforms for the same material point.
struct SkinPaletteJoint {
    current: mat4x4<f32>,
    previous: mat4x4<f32>,
}

struct SkinInstance {
    current_model: mat4x4<f32>,
    history_model: mat4x4<f32>,
    flags: vec4<u32>,
    palette: array<SkinPaletteJoint>,
}

struct SkinInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joint: vec4<u32>,
    @location(4) weight: vec4<f32>,
}

fn skin_normal(transform: mat4x4<f32>, normal: vec3<f32>) -> vec3<f32> {
    let a = transform[0].xyz;
    let b = transform[1].xyz;
    let c = transform[2].xyz;
    let cofactors = mat3x3(cross(b, c), cross(c, a), cross(a, b));
    let sign_of_det = select(-1.0, 1.0, dot(a, cofactors[0]) >= 0.0);
    let deformed = (cofactors * normal) * sign_of_det;
    return normalize(select(normal, deformed, dot(deformed, deformed) > 1e-20));
}
fn skin_octahedral(normal: vec3<f32>) -> vec2<f32> {
    let n = normal / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    return select((1.0 - abs(n.yx)) * select(vec2(-1.0), vec2(1.0), n.xy >= vec2(0.0)),
        n.xy, n.z >= 0.0);
}
