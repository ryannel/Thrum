        out.wake = wake_at(point.position, min(point.carry.y, 0.0)) + point.dent;
        out.wake.x += max(point.carry.y, 0.0) * out.wake.w;
        let orbital = wake_velocity(point.position, min(point.carry.y, 0.0));
        velocity += vec3(orbital.x, 0.0, orbital.y);
        if any(out.wake != vec4(0.0)) || any(orbital != vec2(0.0)) { out.body_flags.w |= 16u; }
