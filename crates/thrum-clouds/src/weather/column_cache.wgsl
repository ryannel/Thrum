@group(0) @binding(6) var<storage, read_write> column_cache: array<ColumnPayload>;

// The cache and all five texture stores belong to the same submission.
// Compare every published word (not merely a hash) at the scheduled row age.
fn column_changed(q: vec2<i32>, payload: ColumnPayload) -> bool {
    let index = u32(q.y) * p.rows.z + u32(q.x);
    if p.generation.z == 0u {
        let prior = column_cache[index];
        if all(prior.column == payload.column) && all(prior.depth == payload.depth)
            && all(prior.bounds == payload.bounds) && all(prior.material.xy == payload.material.xy)
            && all(prior.identity == payload.identity) {
            return false;
        }
    }
    var record = payload;
    if RECORD_COLUMN_WRITES { record.material.z = p.generation.w; }
    column_cache[index] = record;
    return true;
}
