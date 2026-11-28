// Compare each tap at the mean water plane's depth at that texel. Using
// the exit's depth for all taps turns grazing submerged terrain into casters.
fn point_sun_cascade(index: u32, point: vec3<f32>) -> f32 {
    let matrix = shadows.light_view_proj[index];
    let p = (matrix * vec4(point, 1.0)).xyz;
    let uv = p.xy * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) || p.z < 0.0 || p.z > 1.0 {
        return 1.0;
    }
    let plane = cross(matrix[0].xyz, matrix[2].xyz);
    if abs(plane.z) <= 1e-20 { return 1.0; }
    let gradient = -plane.xy / plane.z * vec2(2.0, -2.0);
    let bias = shadows.cascade_metrics[index].w;
    let extent = vec2<f32>(textureDimensions(shadow_maps));
    let pixel = uv * extent - 0.5;
    let first = floor(pixel);
    let blend = fract(pixel);
    var visible = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let offset = vec2(f32(i & 1u), f32(i >> 1u));
        let texel = clamp(first + offset, vec2(0.0), extent - 1.0);
        let tap = (texel + 0.5) / extent;
        let plane_depth = p.z + dot(gradient, tap - uv);
        let depth = textureLoad(shadow_maps, vec2<i32>(texel), i32(index), 0);
        let weight = mix(1.0 - blend, blend, offset);
        visible += weight.x * weight.y * select(0.0, 1.0, depth <= max(0.0, plane_depth + bias));
    }
    return visible;
}

fn point_sun_height(point: vec3<f32>) -> f32 {
    if shadows.horizon.x <= 0.0 { return 1.0; }
    let clip = shadows.height_view_proj * vec4(point.x, 0.0, point.z, 1.0);
    let uv = clip.xy * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return 1.0; }
    let caster = textureLoad(shadow_maps, vec2<i32>(uv * f32(SHADOW_HEIGHT_SIZE)),
        i32(SHADOW_HEIGHT_LAYER), 0);
    let depth = shadows.horizon.x * point.y + shadows.horizon.y;
    return select(0.0, 1.0, caster == 0.0 || caster <= depth);
}

fn point_sun_visibility(point: vec3<f32>) -> f32 {
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x,
        distance(point, shadows.eye.xyz));
    if choice.fade >= 1.0 { return point_sun_height(point); }
    var visible = point_sun_cascade(choice.layer, point);
    if choice.blend > 0.0 {
        visible = mix(visible, point_sun_cascade(choice.layer + 1u, point), choice.blend);
    }
    if choice.fade > 0.0 {
        visible = mix(visible, point_sun_height(point), choice.fade);
    }
    return visible;
}
