// The views a plant is drawn from once, to stand in for it far off: `WOOD_VIEWS` a side over the half
// of the sky above it, with the straight-up one in the middle and the level ones round the edge.
// WOOD_VIEWS and WOOD_TEXELS precede this text.

struct WoodView {
    // From the plant to the eye, and across and up the view.
    toward: vec3<f32>,
    right: vec3<f32>,
    up: vec3<f32>,
}

fn wood_view_toward(cell: vec2<f32>) -> vec3<f32> {
    let at = cell / (WOOD_VIEWS - 1.0) * 2.0 - 1.0;
    let level = vec2(at.x + at.y, at.x - at.y) * 0.5;
    return normalize(vec3(level.x, 1.0 - abs(level.x) - abs(level.y), level.y));
}

// The place among the views of a direction to an eye. One below level sees the plant as from its foot.
fn wood_view_place(toward: vec3<f32>) -> vec2<f32> {
    let above = vec3(toward.x, max(toward.y, 0.0), toward.z);
    let level = above.xz / max(abs(above.x) + above.y + abs(above.z), 1e-5);
    let at = vec2(level.x + level.y, level.x - level.y) * 0.5 + 0.5;
    return clamp(at, vec2(0.0), vec2(1.0)) * (WOOD_VIEWS - 1.0);
}

fn wood_view(cell: vec2<f32>) -> WoodView {
    let toward = wood_view_toward(cell);
    let across = vec3(toward.z, 0.0, -toward.x);
    let right = across / max(length(across), 1e-5);
    return WoodView(toward, right, cross(toward, right));
}

// The middle of a plant of this size.
fn wood_middle(size: vec4<f32>) -> vec3<f32> {
    return vec3(0.0, 0.5 * (size.x + size.z), 0.0);
}

// Half of how wide, high and deep a view is, in metres.
fn wood_reach(size: vec4<f32>, toward: vec3<f32>) -> vec3<f32> {
    let half = 0.5 * (size.x - size.z);
    let level = length(toward.xz);
    return 1.02 * vec3(size.y, half * level + size.y * abs(toward.y), length(vec2(size.y, half)));
}
