// An opaque hit may reject more distant sheet fragments before they
// evaluate the spectrum, foam and reflected and transmitted light.
// Match the ownership and hull tests of water_fragment. Any fragment
// with uncertain coverage stays on the ordinary path.
@fragment fn sea_depth(input: VertexOut) -> Output {
    let row = surface_pixel(input.rest, input.body);
    if !row.owned || inside_hull(input.world) || !(input.world.y - row.bed >= OPAQUE_WATER_DEPTH) {
        discard;
    }
    let pixel = vec2<u32>(input.clip.xy);
    let mask = optics_mask(pixel);
    // A refracted hit on a registered body can shorten the contact path.
    if BODY_OPTICS && (mask & GATHER_BODY_MASK) != 0u { discard; }
    if SEE_THROUGH_WATER && (mask & (GATHER_SHALLOW | GATHER_BODY_MASK)) != 0u {
        // The incident hit can only shorten the path. Defer even hits
        // above the water or in front of this fragment to full shading.
        let d = gather_depth(pixel);
        let distance = length(input.world - view.camera_xyz_time.xyz);
        if d > 0.0 && d - distance < OPAQUE_WATER_DEPTH { discard; }
    }
    // All colour attachments are masked. Only reverse depth is written.
    return Output(vec4(0.0), vec2(0.0), 0.0);
}
