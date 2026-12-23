// The scene's material hook. Edit it and save (or press L): a valid hook draws from the next
// frame; a mistake is reported with its line here and the previous material keeps drawing.
//
// `surface` holds the factors a placement sets; return the factors to shade with.
//   surface.base_colour  linear RGBA, multiplies the base-colour texture
//   surface.roughness    0 (mirror) to 1 (matte)
//   surface.metalness    0 (stone) to 1 (metal)
//   surface.emissive     added radiance, linear RGB
// `at` says where: at.uv, at.world (metres, +Y up) and at.normal (unit, world space).
//
// Try: moss where a surface faces the sky.
//   let up = smoothstep(0.55, 0.85, at.normal.y);
//   out.base_colour = vec4(mix(surface.base_colour.rgb, vec3(0.10, 0.22, 0.05), up), 1.0);
//   out.roughness = mix(surface.roughness, 1.0, up);

fn hash(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + vec3(dot(q, q.yzx + 33.33));
    return fract((r.x + r.y) * r.z);
}

// Smooth noise in 0 to 1 that changes over about `size` metres.
fn mottle(world: vec3<f32>, size: f32) -> f32 {
    let p = world / size;
    let i = floor(p);
    let f = smoothstep(vec3(0.0), vec3(1.0), p - i);
    let low = mix(mix(hash(i), hash(i + vec3(1.0, 0.0, 0.0)), f.x),
                  mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), f.x), f.y);
    let high = mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), f.x),
                   mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), f.x), f.y);
    return mix(low, high, f.z);
}

fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    // The glass is the one white surface here: it glows with the lamp's own warm light.
    if surface.base_colour.r > 0.95 {
        out.emissive = vec3(1.0, 0.62, 0.28) * 600.0;
        return out;
    }
    // Everything but metal is weathered: broad patches, and grain up close. It fades with
    // distance from the middle, where the flat ground takes over.
    let near = 1.0 - smoothstep(7.0, 13.0, length(at.world.xz));
    let patches = mottle(at.world, 0.9) - 0.5;
    let grain = mottle(at.world, 0.05) + mottle(at.world, 0.017) - 1.0;
    let weathered = 1.0 + (0.5 * patches + 0.28 * grain) * near * (1.0 - surface.metalness);
    out.base_colour = vec4(surface.base_colour.rgb * weathered, 1.0);
    return out;
}
