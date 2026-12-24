    let path = sun_path(input.world_position, light.direction_to_light.xyz);
    var sun_factor = path.factor;
    if shadowed {
        if path.submerged {
            sun_factor *= submerged_sun_visibility(receiver.position, path.exit, receiver.dx, receiver.dy);
        } else if faces_sun(n, receiver) {
            sun_factor *= sun_visibility(input,receiver);
        }
    }
    let submerged = path.submerged;
