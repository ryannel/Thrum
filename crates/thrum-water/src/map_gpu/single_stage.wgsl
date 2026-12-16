// No upper interval. The first chart and flow layers are the only samples.
fn isolated_chart(cell: Cell, body: BodyRecord, layer: u32) -> IsolatedChart {
    var water = vec3(body.level.y, 0.0, 0.0);
    var flow = vec2(0.0);
    var inside = true;
    for (var k = 0u; k < 4u; k++) {
        let row = textureLoad(bed_map, cell.corners[k], i32(body.layers.z), 0);
        let gains = textureLoad(bed_map, cell.corners[k], i32(layer), 0);
        water += row.xyz * cell.weights[k];
        flow += gains.xy * cell.weights[k];
        inside = inside && (cell.weights[k] <= 1e-12 || row.w != 0.0);
    }
    return IsolatedChart(MapRow(water, body.gains), flow, inside);
}
