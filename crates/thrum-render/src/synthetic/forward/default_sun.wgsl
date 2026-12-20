    var sun_factor = 1.0;
    if shadowed { sun_factor = sun_visibility(input,receiver); }
    let submerged = false;
