
fn surface_pixel(point: vec2<f32>, slot: u32) -> SurfaceRow {
    return surface_answer(point, map_sample(point), surface_body(slot));
}

// A ray or column has no mesh slot to test. The winning body and its
// material come from one map evaluation. Keep the safe body-zero lookup
// on dry ground, where the sentinel must never index the body table.
fn surface_at(point: vec2<f32>) -> SurfaceRow {
    let answer = map_sample(point);
    let owner = select(answer.body, 0u, answer.body >= map.size_count_sea.z);
    return surface_answer(point, answer, owner);
}

fn surface_answer(point: vec2<f32>, answer: MapAnswer, id: u32) -> SurfaceRow {
    var cell: Cell;
    cell.inside = answer.has_bed;
    cell.bed = answer.bed;
    return surface_row(point, cell, answer.row, id, answer.body == id);
}
