    let dx=dpdx(input.rest);let dy=dpdy(input.rest);
    let sheet_area = cross(dpdx(input.world), dpdy(input.world));
    let wake = wake_at(input.rest, 0.0);
    let wake_slope = wake.yz;
    let wake_dx=dpdx(wake_slope);let wake_dy=dpdy(wake_slope);
