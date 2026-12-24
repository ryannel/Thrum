    var sun_factor = 1.0;
    if shadowed && faces_sun(n, receiver) { sun_factor = sun_visibility(input,receiver); }
    let submerged = false;
