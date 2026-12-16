// The one reach has no possible join or receiving sheet. Read each
// bracketing layer once per corner, sharing wetting and membership
// between the level, current and bands before spatial interpolation.
fn isolated_chart(cell: Cell, body: BodyRecord, layer: u32) -> IsolatedChart {
    let upper = i32(body.joins[0].w);
    let first = i32(body.level.w);
    let lower = select(upper - 1, i32(body.layers.z), upper <= first);
    let live = i32(layer) + upper - first;
    let weight = body.joins[1].w;
    var water = vec3(body.level.y, 0.0, 0.0);
    var flow = vec2(0.0);
    var inside = true;
    for (var k = 0u; k < 4u; k++) {
        let p = cell.corners[k];
        let a = textureLoad(bed_map, p, lower, 0);
        let b = textureLoad(bed_map, p, upper, 0);
        let lo = textureLoad(bed_map, p, live, 0);
        let hi = textureLoad(bed_map, p, live + 1, 0);
        let w = cell.weights[k];
        inside = inside && (w <= 1e-12 || lo.w != 0.0);
        if b.w < 0.0 {
            water += mix(a.xyz, b.xyz, weight) * w;
            flow += mix(lo.xy, hi.xy, weight) * w;
        } else {
            let bed = vec3(cell.heights[k], 0.0, 0.0);
            if weight <= b.w && weight < 1.0 {
                let t = select(1.0, weight / b.w, b.w > 0.0);
                water += mix(a.xyz, bed, t) * w;
                flow += mix(lo.xy, vec2(0.0), t) * w;
            } else {
                let t = select(1.0, (weight - b.w) / (1.0 - b.w), b.w < 1.0);
                water += mix(bed, b.xyz, t) * w;
                flow += (hi.xy * t) * w;
            }
        }
    }
    return IsolatedChart(MapRow(water, body.gains), flow, inside);
}
