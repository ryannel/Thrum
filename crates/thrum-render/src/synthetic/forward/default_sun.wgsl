    var sun_factor = 1.0;
    if shadowed && sun_met(faces_sun(n, receiver), receiver, input.position) {
        sun_factor = sun_visibility(input,receiver);
        sun_shares = false;
    }
    let submerged = false;
