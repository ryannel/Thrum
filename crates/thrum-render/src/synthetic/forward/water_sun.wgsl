    let path = sun_path(input.world_position, light.direction_to_light.xyz);
    var sun_factor = path.factor;
    if shadowed {
        // Where water runs out, its surface lies in the bank's own shadow texels, and under a low Sun
        // the bank would cast a dashed line along the shore. There the bank answers for itself.
        let deep = select(0.0, smoothstep(0.04, 0.2, path.exit.y - input.world_position.y), path.submerged);
        var visible = 0.0;
        if sun_met(deep < 1.0 && faces_sun(n, receiver), receiver, input.position) {
            visible = sun_visibility(input,receiver);
            sun_shares = false;
        }
        if deep > 0.0 {
            visible = mix(visible, submerged_sun_visibility(receiver.position, path.exit, receiver.dx, receiver.dy), deep);
        }
        sun_factor *= visible;
    }
    let submerged = path.submerged;
