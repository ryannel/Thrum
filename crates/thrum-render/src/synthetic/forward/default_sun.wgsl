    var sun_factor = 1.0;
    // The direct BRDF rejects these same normal directions. In complete
    // atmospheric shade the incident Sun is already zero at this receiver.
    if shadowed && dot(n, light.direction_to_light.xyz) > 0.0 && dot(n, v) > 0.0
        && any(direct_sun != vec3(0.0)) {
        sun_factor = sun_visibility(input,receiver);
    }
