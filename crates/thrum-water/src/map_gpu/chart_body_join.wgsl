            water += raw.xyz * cell.weights[k];
        }
        row.water = water;
    }
    return row;
}

fn map_body(
    point: vec2<f32>, cell: Cell, body: BodyRecord, rows: ptr<function, array<MapRow, BODY_LIMIT>>,
) -> MapRow {
    let row = map_own_row(cell, body);
    if body.layers.x != 2u { return row; }
    return chart_row(point, body, row, rows);
}
