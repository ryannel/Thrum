@group(3) @binding(38) var<storage, read> accepted_wake_endpoints: array<vec2<f32>>;
@group(3) @binding(39) var<uniform> accepted_wake: WakeSettings;

fn accepted_wake_plane(world: vec2<f32>, window: vec4<f32>, base: u32) -> f32 {
    let grid = (world - window.xy) / window.z;
    if any(grid < vec2(0.0)) || any(grid >= vec2(f32(WAKE_SIDE - 1u))) {
        return 0.0;
    }
    let at = vec2<u32>(grid);
    let w = fract(grid);
    let first = base + at.y * WAKE_SIDE + at.x;
    let second = first + WAKE_SIDE;
    let a = mix(accepted_wake_endpoints[first].x, accepted_wake_endpoints[first + 1u].x, w.x);
    let b = mix(accepted_wake_endpoints[second].x, accepted_wake_endpoints[second + 1u].x, w.x);
    return mix(a, b, w.y);
}

fn accepted_wake_height(world: vec2<f32>) -> f32 {
    if accepted_wake.clocks.z == 0.0 { return 0.0; }
    let before = accepted_wake_plane(world, accepted_wake.origins[0], accepted_wake.bases.x)
        + accepted_wake_plane(world, accepted_wake.origins[1], accepted_wake.bases.y);
    let after = accepted_wake_plane(world, accepted_wake.origins[2], accepted_wake.bases.z)
        + accepted_wake_plane(world, accepted_wake.origins[3], accepted_wake.bases.w);
    var displacement = mix(before, after, accepted_wake.clocks.x);
    if accepted_wake.fine_clock.z != 0.0 {
        let fine_before = accepted_wake_plane(world, accepted_wake.fine_origins[0], accepted_wake.fine_bases.x);
        let fine_after = accepted_wake_plane(world, accepted_wake.fine_origins[1], accepted_wake.fine_bases.y);
        displacement += mix(fine_before, fine_after, accepted_wake.fine_clock.x);
    }
    return displacement;
}
