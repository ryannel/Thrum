const BREAKING_FOAM_CENTRE: f32 = 0.21;
const BREAKING_FOAM_FACE_REACH: f32 = 0.61;
const BREAKING_FOAM_WAKE_REACH: f32 = 1.40;

fn breaking_front_cover(phase: f32, strength: f32, continuity: f32, breakup: f32) -> f32 {
    // The body of the front covers the falling face. Narrow it towards
    // the shoulder as well as fading it, so the end cannot be a white cap.
    let taper = smoothstep(0.20, 0.88, continuity);
    let face_reach = mix(0.19, BREAKING_FOAM_FACE_REACH, taper);
    let back_reach = mix(0.19, 0.50, taper);
    let face = (1.0 - smoothstep(0.03, face_reach, phase))
        * (1.0 - smoothstep(0.03, back_reach, -phase));

    // Behind the moving lip the same foam opens into broken whitewater.
    // Its reach collapses at the same shoulder as the face.
    let wake_reach = mix(back_reach, BREAKING_FOAM_WAKE_REACH, taper);
    let wake = smoothstep(0.02, 0.32, -phase)
        * (1.0 - smoothstep(0.16, max(0.20, wake_reach), -phase));
    return strength * continuity * max(face, 0.68 * taper * breakup * wake);
}
