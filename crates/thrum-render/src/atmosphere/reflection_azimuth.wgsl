fn sky_uv(direction: vec3<f32>, sun_phi: f32) -> vec2<f32> {
    var azimuth = 0.0;
    if dot(direction.xz, direction.xz) > 1e-10 {
        let relative = atan2(direction.z, direction.x) - sun_phi;
        let offset = select(0.0, -2.0 * PI, relative > PI);
        azimuth = relative + select(offset, 2.0 * PI, relative < -PI);
    }
