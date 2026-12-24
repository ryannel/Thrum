// One copy of a model, read from the frame's rows. LIVE_GROUP precedes this text.
//
// A copy is seven rows: three of its object-to-world transform, three of the transform it had in
// the last submitted frame, and its options. A pose is three rows for each joint, and a copy whose
// surfaces face another way than its transform turns them has three rows for that.
@group(LIVE_GROUP) @binding(4) var<storage, read> live_rows: array<vec4<f32>>;

struct LiveMatrix {
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
}

fn live_matrix(row: u32) -> LiveMatrix {
    return LiveMatrix(live_rows[row], live_rows[row + 1u], live_rows[row + 2u]);
}

// x: material row, y: has motion in its lowest bit and above it the first row its normals turn by, or
// zero for the transform's, z: first row of the pose, w: first row of the pose before it.
fn live_options(row: u32) -> vec4<u32> {
    return bitcast<vec4<u32>>(live_rows[row + 6u]);
}

fn live_point(by: LiveMatrix, at: vec3<f32>) -> vec3<f32> {
    let point = vec4(at, 1.0);
    return vec3(dot(by.x, point), dot(by.y, point), dot(by.z, point));
}

// A direction square to a surface that `by` moves, whatever its scale on each axis.
fn live_normal(by: LiveMatrix, normal: vec3<f32>) -> vec3<f32> {
    let a = cross(by.y.xyz, by.z.xyz);
    let b = cross(by.z.xyz, by.x.xyz);
    let c = cross(by.x.xyz, by.y.xyz);
    let side = select(-1.0, 1.0, dot(by.x.xyz, a) >= 0.0);
    let turned = vec3(dot(a, normal), dot(b, normal), dot(c, normal)) * side;
    return normalize(select(normal, turned, dot(turned, turned) > 1e-24));
}

struct LiveSkin {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joint: vec4<u32>,
    @location(4) weight: vec4<f32>,
}

fn live_pose(first: u32, joint: vec4<u32>, weight: vec4<f32>) -> LiveMatrix {
    var sum = LiveMatrix(vec4(0.0), vec4(0.0), vec4(0.0));
    for (var i = 0u; i < 4u; i++) {
        if weight[i] == 0.0 { continue; }
        let one = live_matrix(first + joint[i] * 3u);
        sum.x += one.x * weight[i];
        sum.y += one.y * weight[i];
        sum.z += one.z * weight[i];
    }
    return sum;
}
