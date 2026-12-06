// A chart keeps its body identity while borrowing the shore phase and contour
// through the same join that supplies its physical datum, current and gains.
struct SurfJoin {
    weights: array<f32, BODY_LIMIT>,
    previous: bool,
}

fn surf_body_at(id: u32, previous: bool) -> BodyRecord {
    var body = map.bodies[id];
    if previous { body.level.y = body.level.z - body.level.x; }
    return body;
}

fn surf_join(point: vec2<f32>, cell: Cell, body: u32, previous: bool) -> SurfJoin {
    var result: SurfJoin;
    result.previous = previous;
    result.weights[body] = 1.0;
    var rows: array<MapRow, BODY_LIMIT>;
    for (var i = 0u; i <= body; i++) {
        rows[i] = map_body(point, cell, surf_body_at(i, previous), &rows);
    }
    // Receivers precede the chart that names them. Propagate its share in
    // reverse order so a lower chart can in turn lend its receiving shore.
    for (var next = body + 1u; next > 0u; next--) {
        let id = next - 1u;
        let record = surf_body_at(id, previous);
        let share = result.weights[id];
        if share <= 0.0 || record.layers.x != 2u { continue; }
        let own = map_own_row(cell, record);
        var weights = vec2(0.0);
        var total = 1.0;
        var full = false;
        for (var e = 0u; e < record.layers.w; e++) {
            let receiver = u32(record.joins[e].x);
            let w = chart_join_weight(point, record, e, own.water.x, rows[receiver].water.x);
            if w >= 1.0 {
                result.weights[receiver] += share;
                result.weights[id] = 0.0;
                full = true;
                break;
            }
            weights[e] = w / (1.0 - w);
            total += weights[e];
        }
        if full { continue; }
        result.weights[id] = share / total;
        for (var e = 0u; e < record.layers.w; e++) {
            result.weights[u32(record.joins[e].x)] += share * (weights[e] / total);
        }
    }
    return result;
}

fn surf_join_sample(join: SurfJoin, cell: Cell, point: vec2<f32>, direction: u32,
    wavelength: f32, local: bool) -> ShoreSample {
    var result = ShoreSample(0.0, vec2(0.0), 1.0, true);
    for (var id = 0u; id < map.size_count_sea.z; id++) {
        let weight = join.weights[id];
        let record = surf.bodies[id];
        if weight == 0.0 || record.count == 0u { continue; }
        let stages = surf_stages(record, surf_body_at(id, join.previous).level.y);
        let sample = shore_sample(cell, point, stages, direction, wavelength, local);
        result.exposure += weight * (sample.exposure - 1.0);
        result.valid = result.valid && sample.valid;
        if sample.valid {
            result.lag += weight * sample.lag;
            result.gradient += weight * sample.gradient;
        }
    }
    return result;
}
