// The ground in a view beside the picture, such as the one that a lake reflects. What lies past the
// view's plane is left out after the shading, which measures one pixel against the next.
// Blades are picked for the eye of the picture alone, so none stand here.
const GROUND_HAS_BLADES: bool = false;

@fragment fn ground_mirrored_fragment(input: GroundOutput, @builtin(front_facing) front_facing: bool)
    -> SecondaryOpaqueOutput {
    let plain = ground_plain(input);
    let colour = ground_shade(input, plain, front_facing, false);
    if outside_secondary_clip(plain) { discard; }
    return secondary_fragment_output(colour);
}

@fragment fn ground_mirrored_shadowed_fragment(input: GroundOutput,
    @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    let plain = ground_plain(input);
    let colour = ground_shade(input, plain, front_facing, true);
    if outside_secondary_clip(plain) { discard; }
    return secondary_fragment_output(colour);
}
