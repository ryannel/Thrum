// Compare each tap at the mean water plane's depth at that texel. Using
// the exit's depth for all taps turns grazing submerged terrain into casters.
fn point_sun_cascade(index: u32, point: vec3<f32>, filter_footprint: bool) -> f32 {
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
    if filter_footprint {
        let depth_gradient = gradient / extent;
        var coverage = point_sun_footprint(pixel, extent, index, p.z + bias, depth_gradient, vec2(0.0));
        if shadows.cascade_metrics[index].x > SUN_OUTLINE_RADIUS { return coverage; }
        // Integrate the same shifted rasters that keep the opaque receiver's
        // low-Sun shadow edge continuous. Filtering one raster cannot recover
        // caster coverage that it missed altogether.
        let first = u32(shadows.profile.w) + 3u * index;
        for (var sample = 0u; sample < 3u; sample++) {
            coverage += point_sun_footprint(pixel, extent, first + sample,
                p.z + bias, depth_gradient, SUN_OUTLINE_PHASES[sample]);
        }
        return coverage * 0.25;
    }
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

// A small separable tent integrates a magnified shadow texel over the
// receiver. Use the same plane-corrected comparison at every tap. A
// deeper caster on the bank must not become a shadow on the water.
fn point_sun_footprint(pixel: vec2<f32>, extent: vec2<f32>, layer: u32,
                       at_receiver: f32, gradient: vec2<f32>, phase: vec2<f32>) -> f32 {
    let first = floor(pixel - phase);
    let fraction = pixel - phase - first;
    // A shadow texel covers a range of depths on a horizontal receiver.
    // Integrate that interval as well as the spatial taps: a rising sheet
    // must not flip the whole comparison when it crosses one terrain texel.
    let half_depth = max(1e-8, 0.75 * (abs(gradient.x) + abs(gradient.y)));
    var visible = 0.0;
    for (var y = -1; y <= 2; y++) {
        for (var x = -1; x <= 2; x++) {
            let offset = vec2(f32(x), f32(y));
            let texel = clamp(first + offset, vec2(0.0), extent - 1.0);
            let plane_depth = at_receiver + dot(gradient, texel + phase - pixel);
            let caster = textureLoad(shadow_maps, vec2<i32>(texel), i32(layer), 0);
            let weight = max(vec2(0.0), 2.0 - abs(offset - fraction));
            let coverage = smoothstep(-half_depth, half_depth, plane_depth - caster);
            visible += weight.x * weight.y * select(coverage, 1.0, caster == 0.0);
        }
    }
    return visible * (1.0 / 16.0);
}

fn point_sun_height(point: vec3<f32>, filter_footprint: bool) -> f32 {
    if shadows.horizon.x <= 0.0 { return 1.0; }
    let clip = shadows.height_view_proj * vec4(point.x, 0.0, point.z, 1.0);
    let uv = clip.xy * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return 1.0; }
    let depth = shadows.horizon.x * point.y + shadows.horizon.y;
    if filter_footprint {
        let extent = vec2(f32(SHADOW_HEIGHT_SIZE));
        return point_sun_footprint(uv * extent - 0.5, extent, SHADOW_HEIGHT_LAYER, depth, vec2(0.0), vec2(0.0));
    }
    let caster = textureLoad(shadow_maps, vec2<i32>(uv * f32(SHADOW_HEIGHT_SIZE)),
        i32(SHADOW_HEIGHT_LAYER), 0);
    return select(0.0, 1.0, caster == 0.0 || caster <= depth);
}

fn point_sun_sample(point: vec3<f32>, filter_footprint: bool) -> f32 {
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x,
        distance(point, shadows.eye.xyz));
    if choice.fade >= 1.0 { return point_sun_height(point, filter_footprint); }
    var visible = point_sun_cascade(choice.layer, point, filter_footprint);
    if choice.blend > 0.0 {
        visible = mix(visible, point_sun_cascade(choice.layer + 1u, point, filter_footprint), choice.blend);
    }
    if choice.fade > 0.0 {
        visible = mix(visible, point_sun_height(point, filter_footprint), choice.fade);
    }
    return visible;
}

fn point_sun_visibility(point: vec3<f32>) -> f32 {
    return point_sun_sample(point, false);
}

fn point_sun_visibility_footprint(point: vec3<f32>) -> f32 {
    return point_sun_sample(point, true);
}
