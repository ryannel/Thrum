// Broad mineral colour and roughness only. The normal comes from the placement's normal slot.
fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var rock = surface;
    let seam = sin(1.275 * at.world.y + 0.77 * at.world.x)
        + 0.46 * sin(1.84 * at.world.z - 1.37 * at.world.x + 0.66 * at.world.y);
    let mineral = smoothstep(-0.9, 0.95, seam);
    rock.base_colour = vec4(surface.base_colour.rgb
        * mix(vec3(0.7, 0.69, 0.67), vec3(1.0, 0.97, 0.89), mineral), surface.base_colour.a);
    rock.roughness = mix(surface.roughness, 0.95, mineral);
    return rock;
}
