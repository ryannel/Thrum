// The documented scroll on the left card; the right card shows the same band held at zero
// seconds. V increases down each card, so the left band moves down a quarter card per second.
fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    // Only the two cards, which stand in the plane z = -9 facing the camera.
    if abs(at.world.z + 9.0) > 0.05 || at.normal.z < 0.9 {
        return out;
    }
    let seconds = select(cooked_simulation_seconds(), 0.0, at.world.x > 0.0);
    if fract(at.uv.y - 0.25 * seconds) < 0.125 {
        out.base_colour = vec4(1.0, 0.82, 0.08, 1.0);
        out.roughness = 0.6;
    }
    return out;
}
