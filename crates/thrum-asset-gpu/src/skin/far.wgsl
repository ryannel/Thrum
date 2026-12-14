// Stable placement slot. Clip x,y,z are first row, row count and one-shot flag.
struct FarRecord {
    model: mat4x4<f32>,
    clip: vec3<u32>,
    phase: f32,
    views: vec4<u32>,
}
struct FarPair {
    current: FarRecord,
    previous: FarRecord,
}
