    if FOAM_ENABLED { opacity=max(opacity,whitewater.y); }
    var reactive = clamp(fresnel + 0.1 + whitewater.y, 0.0, 1.0);
    reactive = max(reactive, paths.mirror_coverage * sqrt(fresnel));
    if paths.mirror >= 0 {
        reactive = mirror_reactivity(paths.mirror, input.clip.xy, input.world.y,
            max(sqrt(variance), length(n.xz)), whitewater.y, reactive);
        // Clip interpolation can leave roundoff in a stationary reprojection.
        // At an image border even that error can put history outside the view.
        screen_motion = select(screen_motion, vec2(0.0), abs(screen_motion) < vec2(0.001));
    }
    if switched_lens_medium(vec2<u32>(input.clip.xy), input.before_lens) {
        reactive = 1.0;
    }
    if under.a > 0.0 {
        // Mix in premultiplied form and return straight alpha for the sheet's
        // blend state. At zero coverage this approaches the dry composition.
        let alpha = mix(opacity, 1.0, under.a);
        let radiance = mix(colour * opacity, under.rgb, under.a) / alpha;
        reactive = max(reactive, max(under.a, 4.0 * under.a * (1.0 - under.a)));
        return Output(vec4(radiance, alpha), screen_motion, reactive);
    }
    return Output(vec4(colour, opacity), screen_motion, reactive);
}
