struct IsolatedChart {
    row: MapRow,
    flow: vec2<f32>,
    inside: bool,
}

// The map consists of this one chart. Match map_sample, including dry
// continuations and the connected margin. No receiver row can win here.
fn surface_pixel(point: vec2<f32>, slot: u32) -> SurfaceRow {
    let cell = map_cell(point);
    let body = map.bodies[0];
    let layer = map.flow_layers[0];
    var row = MapRow(vec3(0.0), vec4(0.0));
    var owned = false;
    var flow = vec2(0.0);
    if cell.inside && layer.z != 0u && (cell.candidates & 1u) != 0u {
        let current = isolated_chart(cell, body, layer.x);
        row = current.row;
        let inside = current.inside;
        if !inside { row = continued_chart(cell, body, row); }
        let level = row.water.x;
        owned = inside && cell.bed < level;
        if cell.bed >= level && cell.bed <= level + map.origin_spacing_margin.w {
            for (var k = 0u; k < 4u && !owned; k++) {
                if cell.weights[k] <= 0.0 { continue; }
                let source = textureLoad(bed_map, cell.corners[k], i32(body.layers.y), 0);
                if source.w != 0.0 { owned = map_reaches(cell, k, source.x, false); }
            }
        }
        if layer.y != 0u { flow = current.flow; }
    }
    if !owned { row = MapRow(vec3(0.0), vec4(0.0)); }
    return flow_row(point, cell, row, 0u, owned, flow);
}

fn surface_at(point: vec2<f32>) -> SurfaceRow {
    return surface_pixel(point, 1u);
}
