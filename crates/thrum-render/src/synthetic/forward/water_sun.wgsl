    let path = sun_path(input.world_position, light.direction_to_light.xyz);
    var sun_factor = path.factor;
    if shadowed {
        if path.submerged {
            sun_factor *= point_sun_visibility(path.exit);
        } else {
            sun_factor *= sun_visibility(input,receiver);
        }
    }
    let submerged = path.submerged;
