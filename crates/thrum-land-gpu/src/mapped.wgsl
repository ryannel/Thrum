// For a scene whose Sun is found in maps, which needs nothing more.
fn ground_receives(plain: VertexOutput, _surface: vec4<f32>) -> VertexOutput {
    return plain;
}
// Whether the Sun reaches a point of a blade, from the four texels round it in the map that is
// finest there. The ground slopes on under those texels, and does not hide its own grass.
fn grass_sun(point: vec3<f32>, slope: vec3<f32>) -> f32 {
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x,
        distance(point, view.camera_xyz_time.xyz));
    if choice.fade >= 1.0 { return 1.0; }
    let metrics = shadows.cascade_metrics[choice.layer];
    let matrix = shadows.light_view_proj[choice.layer];
    let lifted = point + slope * (0.05 + 1.5 * metrics.y);
    let place = (matrix * vec4(lifted, 1.0)).xyz;
    let uv = place.xy * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || place.z < 0.0 || place.z > 1.0 { return 1.0; }
    let east = vec3(slope.y, -slope.x, 0.0);
    let south = vec3(0.0, -slope.z, slope.y);
    let plane = cross((matrix * vec4(east, 0.0)).xyz, (matrix * vec4(south, 0.0)).xyz);
    var rises = vec2(0.0);
    if abs(plane.z) > 1e-12 { rises = -plane.xy / plane.z * vec2(2.0, -2.0); }
    let extent = vec2<f32>(textureDimensions(shadow_maps));
    let texel = uv * extent - 0.5;
    let first = floor(texel);
    let part = texel - first;
    var seen = 0.0;
    for (var index = 0u; index < 4u; index++) {
        let step = vec2(f32(index & 1u), f32(index >> 1u));
        let at = clamp(first + step, vec2(0.0), extent - 1.0);
        let caster = textureLoad(shadow_maps, vec2<i32>(at), i32(choice.layer), 0);
        let own = place.z + max(dot(rises, (at + 0.5) / extent - uv), 0.0) + metrics.w;
        let share = mix(1.0 - part, part, step);
        seen += share.x * share.y * select(0.0, 1.0, caster <= own);
    }
    return seen;
}
