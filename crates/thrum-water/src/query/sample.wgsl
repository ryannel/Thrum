
fn plain_query(point: QueryPoint, gain: f32) -> QueryWave {
    return QueryWave(long_wave(point.position - settings.origin, point.dt, gain,
        settings.lengths_chop.w, settings.components), 0u, 0u);
}

fn write_answer(index: u32, point: QueryPoint, gains: vec4<f32>, result: QueryWave) {
    let row = point.level_current_bed;
    var out: Answer;
    out.body_flags = vec4(point.body, 0u, point.flags & 1u, 0u);
    out.current_bed = vec4(row.yzw, 0.0);
    // A stage change can make a dry or sheltered point gain wave support
    // before its use tick. Keep the actual frame samples for that case.
    let carriage = query_carriage(index, point);
    var bands: array<CarriedColumn, 3>;
