fn breaking_front_cover(phase: f32, strength: f32, continuity: f32) -> f32 {
    // Narrow the front into a thin fringe before its intensity fades out.
    let taper = continuity * continuity;
    let width = mix(0.095, 0.68, taper);
    let distance = abs(phase - 0.21);
    let section = 1.0 - smoothstep(0.18 * width, width, distance);
    return strength * continuity * section;
}
