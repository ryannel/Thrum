    if !row.owned || inside_hull(input.world) { discard; }
    let surf_normal = input.surf_normal_variance.xyz;
    let use_sheet_normal = false;
    let tail=0.;
    let film_rest = input.rest;
    let film_dx = dx;
    let film_dy = dy;
    let decorrelated=vec2(0.);
    var slope = wake_slope;
    let wake_xx = dot(vec2(wake_dx.x, wake_dy.x), vec2(wake_dx.x, wake_dy.x));
    let wake_xz = dot(vec2(wake_dx.x, wake_dy.x), vec2(wake_dx.y, wake_dy.y));
    let wake_zz = dot(vec2(wake_dx.y, wake_dy.y), vec2(wake_dx.y, wake_dy.y));
    var covariance = vec3(wake_xx, wake_xz, wake_zz) / 12.0;
    let differential = vec3(1.0, 0.0, 1.0);
