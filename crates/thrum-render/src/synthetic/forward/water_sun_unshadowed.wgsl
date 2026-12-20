    let path = sun_path(input.world_position, light.direction_to_light.xyz);
    let sun_factor = path.factor;
    let submerged = path.submerged;
