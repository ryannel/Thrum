@group(3) @binding(4) var<storage, read> far_pairs: array<FarPair>;
@group(3) @binding(5) var pose_rows: texture_2d<f32>;

fn far_matrix(j: u32, row: u32) -> mat4x4<f32> {
    let x = 4u * j;
    return mat4x4(textureLoad(pose_rows, vec2(x, row), 0),
        textureLoad(pose_rows, vec2(x+1u, row), 0),
        textureLoad(pose_rows, vec2(x+2u, row), 0),
        textureLoad(pose_rows, vec2(x+3u, row), 0));
}

fn far_skin(input: SkinInput, record: FarRecord) -> mat4x4<f32> {
    let n = record.clip.y;
    let once = record.clip.z != 0u;
    let cursor = record.phase * f32(select(n, n-1u, once));
    let a = min(u32(cursor), n-1u);
    let b = select((a+1u)%n, min(a+1u,n-1u), once);
    let f = cursor-f32(a);
    var result = mat4x4<f32>();
    for (var k = 0u; k < 4u; k++) {
        if input.weight[k] > 0.0 {
            let first_pose = far_matrix(input.joint[k], record.clip.x+a);
            let next_pose = far_matrix(input.joint[k], record.clip.x+b);
            result += (first_pose*(1.0-f)+next_pose*f)*input.weight[k];
        }
    }
    return result;
}
