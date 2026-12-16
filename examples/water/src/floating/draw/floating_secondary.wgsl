fn receiver_sun(_point: vec3<f32>, _normal: vec3<f32>, _clip: vec4<f32>) -> ReceiverSun {
    return ReceiverSun(1.0,0.0);
}

@fragment fn floating_mirror_fragment(input: FloatingFragment) -> SecondaryOpaqueOutput {
    if secondary_view.options.x > 0.0 && dot(secondary_view.clip_plane, vec4(input.world, 1.0)) < 0.0 {
        discard;
    }
    return SecondaryOpaqueOutput(vec4(floating_colour(input), 1.0), 0xffffffffu);
}
