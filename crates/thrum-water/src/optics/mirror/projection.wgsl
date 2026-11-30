fn mirror_uv(record: SecondaryViewRecord, point: vec3<f32>) -> vec2<f32> {
    let clip = record.view_proj * vec4(point, 1.0);
    if clip.w <= 0.0 { return vec2(-1.0); }
    return clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
}

fn mirror_texel(uv: vec2<f32>, extent: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(uv * extent);
}
