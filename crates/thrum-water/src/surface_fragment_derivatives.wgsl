    let use_projected_footprint = PROJECTED_WATER_FOOTPRINT && project_footprint;
    let footprint = water_footprint(input, use_projected_footprint);
    let dx = footprint.dx;
    let dy = footprint.dy;
    let sheet_area = footprint.area;
    let wake = wake_at(input.rest, 0.0);
    let wake_slope = wake.yz;
    var wake_dx: vec2<f32>;
    var wake_dy: vec2<f32>;
    if use_projected_footprint {
        wake_dx = wake_at(input.rest + dx, 0.0).yz - wake_slope;
        wake_dy = wake_at(input.rest + dy, 0.0).yz - wake_slope;
    } else {
        wake_dx = dpdx(wake_slope);
        wake_dy = dpdy(wake_slope);
    }
