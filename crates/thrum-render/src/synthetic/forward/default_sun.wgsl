    var sun_factor = 1.0;
    // The search is the dearest thing a surface does, and one that faces away from the Sun gets
    // nothing from it whatever the search would say.
    if shadowed && dot(n, light.direction_to_light.xyz) > 0.0 { sun_factor = sun_visibility(input,receiver); }
    let submerged = false;
