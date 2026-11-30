fn sky_uv(direction: vec3<f32>, sun: vec3<f32>) -> vec2<f32> {
    var azimuth=0.0;
    if dot(direction.xz,direction.xz)>1e-10 {
        let relative=atan2(direction.z,direction.x)-sun_azimuth(sun);
        azimuth=atan2(sin(relative),cos(relative));
    }
