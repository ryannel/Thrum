fn aerial_uv(screen_position: vec4<f32>) -> vec2<f32> {
    return clamp(screen_position.xy * view_aux.viewport_inv_viewport.zw, vec2(0.0), vec2(1.0));
}
// Decode the stored solar term of the view volume, which has the deck's shade and light in it. The
// camera sees the air of a clear sky brighter than it is, and that of a covered one as it is. The deck
// behind it is drawn so, and brighter air would be a bright line where the land meets the deck.
fn aerial_radiance(scatter: vec3<f32>) -> vec3<f32> {
    let seen = mix(seen_brightness(aerial_frame, scatter/SKY_LUT_GAIN), 1.0, environment_light.sky_diffuse[4].w);
    return scatter * (aerial_frame.sun_lux.w / SKY_LUT_GAIN) * aerial_frame.colour_brightness.rgb * seen;
}

fn composite_aerial(sample: AerialSample, surface: vec3<f32>, solar_scatter: vec3<f32>) -> vec3<f32> {
    return sample.transmission * surface + aerial_radiance(solar_scatter) + vec3(sample.night);
}
