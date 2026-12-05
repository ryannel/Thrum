struct MirrorHistory {
    state: vec4<u32>,
    hulls: array<vec4<f32>, MIRROR_HULL_CAPACITY>,
}

struct WaterMirrors {
    levels: vec4<f32>,
    hollows: vec4<u32>,
    history: array<MirrorHistory, 2>,
    records: array<SecondaryViewRecord, 2>,
}
