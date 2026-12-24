// Flat pictures on the surfaces of the finished scene.
struct Mark {
    at: vec3<f32>, alpha: f32,
    right: vec3<f32>, half_width: f32,
    up: vec3<f32>, half_height: f32,
    normal: vec3<f32>, deep: f32,
    light: vec3<f32>, look: u32,
    frame: vec4<u32>,
}
@group(3) @binding(1) var<storage, read> marks: array<Mark>;

struct Box {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) at: vec4<f32>,
    @location(1) @interpolate(flat) right: vec4<f32>,
    @location(2) @interpolate(flat) up: vec4<f32>,
    @location(3) @interpolate(flat) normal: vec4<f32>,
    @location(4) @interpolate(flat) light: vec4<f32>,
    @location(5) @interpolate(flat) frame: vec4<u32>,
    @location(6) @interpolate(flat) look: u32,
}

@vertex fn mark_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Box {
    // The six sides of a box as one strip of fourteen corners.
    let bit = 1u << vertex;
    let corner = vec3(f32((0x287au & bit) != 0u), f32((0x02afu & bit) != 0u), f32((0x31e3u & bit) != 0u)) * 2.0 - 1.0;
    let mark = marks[index];
    let world = mark.at + mark.right * (corner.x * mark.half_width) + mark.up * (corner.y * mark.half_height)
        + mark.normal * (corner.z * mark.deep);
    return Box(view.view_proj * vec4(world, 1.0), vec4(mark.at, mark.alpha), vec4(mark.right, mark.half_width),
        vec4(mark.up, mark.half_height), vec4(mark.normal, mark.deep), vec4(mark.light, 0.0), mark.frame, mark.look);
}

// The step to a neighbour on the same surface: the nearer of the two sides.
fn step_on(pixel: vec2<i32>, here: vec3<f32>, way: vec2<i32>) -> vec3<f32> {
    let one = scene_place(pixel + way).xyz - here;
    let other = here - scene_place(pixel - way).xyz;
    return select(other, one, dot(one, one) < dot(other, other));
}

@fragment fn mark_fragment(box: Box) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(box.clip.xy);
    let at = scene_place(pixel).xyz;
    let away = at - box.at.xyz;
    let place = vec3(dot(away, box.right.xyz) / box.right.w, dot(away, box.up.xyz) / box.up.w,
        dot(away, box.normal.xyz) / box.normal.w);
    // How far one pixel reaches, taken before any pixel of its group is thrown away.
    let step_x = step_on(pixel, at, vec2(1, 0));
    let step_y = step_on(pixel, at, vec2(0, 1));
    if any(abs(place) > vec3(1.0)) { discard; }
    let to_eye = view.camera_xyz_time.xyz - at;
    var surface = normalize(cross(step_x, step_y));
    surface *= select(-1.0, 1.0, dot(surface, to_eye) >= 0.0);
    // A side of the thing that leans more than 60 degrees from it takes no mark.
    let leans = smoothstep(0.5, 0.6, dot(surface, box.normal.xyz));
    var tint = vec4(0.0);
    if (box.look & 256u) != 0u {
        let whole = u16_pair(box.frame.w);
        let size = u16_pair(box.frame.y);
        let texel = (place.xy * vec2(0.5, -0.5) + 0.5) * whole - u16_pair(box.frame.z);
        if any(texel < vec2(-0.5)) || any(texel > size + 0.5) { discard; }
        let dims = vec2<f32>(textureDimensions(sheet));
        let scale = whole / (2.0 * vec2(box.right.w, box.up.w));
        let reach = max(length(vec2(dot(step_x, box.right.xyz), dot(step_x, box.up.xyz)) * scale),
            length(vec2(dot(step_y, box.right.xyz), dot(step_y, box.up.xyz)) * scale));
        tint = textureSampleLevel(sheet, sheet_sampler, (u16_pair(box.frame.x) + texel) / dims,
            i32(box.look >> 24u), clamp(log2(max(reach, 1.0)), 0.0, 3.0));
    } else {
        let soft = max(0.0, 1.0 - dot(place.xy, place.xy));
        tint = vec4(vec3(0.02), 1.0) * (0.85 * smoothstep(0.0, 0.6, soft));
    }
    let show = leans * box.at.w * smoothstep(1.0, 0.8, abs(place.z));
    if tint.a * show < 0.002 { discard; }
    let lit = paper(at, surface, max(dot(surface, environment_sun_direction()), 0.0), box.look) + box.light.rgb;
    let uv = box.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(at, uv);
    let colour = (tint.rgb * lit * air.transmission + air.scatter * tint.a) * environment_storage_scale();
    return vec4(colour, tint.a) * show;
}
