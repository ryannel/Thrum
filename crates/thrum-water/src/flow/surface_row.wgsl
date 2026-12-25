
// The swash of a cell's own water where nothing joins it. A river that meets another one mixes the
// waves of both, so there it is the most that the map allows.
fn own_swash(cell: Cell, id: u32, gains: vec4<f32>) -> f32 {
    let body = map.bodies[id];
    let most = map.origin_spacing_margin.w;
    var flow = vec2(0.0);
    if map.flow_layers[0].y != 0u && body.layers.x == 2u {
        for (var e = 0u; e < body.layers.w; e++) {
            if map.bodies[u32(body.joins[e].x)].layers.x == 2u { return most; }
        }
        flow = chart_flow(cell, body, map.flow_layers[id].x).xy;
    }
    return flow_swatch(gains * water.heights, flow, map.swash.x, most);
}

fn surface_row(point: vec2<f32>, cell: Cell, row: MapRow, body: u32, owned: bool) -> SurfaceRow {
    let raw_flow = select(vec2(0.0), map_flow(point, body).xy, map.flow_layers[0].y != 0u);
    return flow_row(point,cell,row,body,owned,raw_flow);
}

fn flow_row(point:vec2<f32>,cell:Cell,row:MapRow,body:u32,owned:bool,raw_flow:vec2<f32>)->SurfaceRow{
    let depth = select(1e30, row.water.x - cell.bed, cell.inside);
    let swash = flow_swatch(row.gains * water.heights, raw_flow, map.swash.x, map.origin_spacing_margin.w);
    let gains = limit_wind_with_flow(row.gains, water.heights, depth, swash);
    let record = map.bodies[body];
    let previous = row.water.x + record.level.z - (record.level.x + record.level.y);
    var loss = 0.0;
    var loss_without_long = 0.0;
    if FOAM_ENABLED {
        loss = lost_wave_power(row.gains, gains, water.heights);
        if SURF_CACHE_ENABLED {
            loss_without_long = lost_wave_power(vec4(0.0, row.gains.yzw),
                vec4(0.0, gains.yzw), water.heights);
        }
    }
    return SurfaceRow(row.water.x, previous, gains, select(-1e30, cell.bed, cell.inside),
