struct WaterFootprint {
    dx: vec2<f32>,
    dy: vec2<f32>,
    area: vec3<f32>,
}

fn projected_water_footprint(input: VertexOut) -> WaterFootprint {
    // Linearize the forward projection at this sample. The two tangents map
    // rest metres to world metres; the perspective quotient maps them to NDC.
    // Invert its two columns to map one horizontal/vertical pixel back to rest.
    let a = view.view_proj * vec4(input.rest_tangent_x, 0.0);
    let b = view.view_proj * vec4(input.rest_tangent_z, 0.0);
    let ndc = input.clip.xy * (vec2(2.0, -2.0) * view_aux.viewport_inv_viewport.zw) + vec2(-1.0, 1.0);
    let u = a.xy - ndc * a.w;
    let v = b.xy - ndc * b.w;
    let det = u.x * v.y - u.y * v.x;
    // Keep a finite footprint at a grazing tangent or a crest silhouette.
    let stable_det = select(-1.0, 1.0, det >= 0.0) * max(abs(det), 1.0e-3);
    let pixel = vec2(2.0, -2.0) * view_aux.viewport_inv_viewport.zw
        / (input.clip.w * stable_det);
    return WaterFootprint(
        vec2(v.y, -u.y) * pixel.x,
        vec2(-v.x, u.x) * pixel.y,
        cross(input.rest_tangent_x, input.rest_tangent_z),
    );
}

fn water_footprint(input: VertexOut) -> WaterFootprint {
    if PROJECTED_WATER_FOOTPRINT { return projected_water_footprint(input); }
    return WaterFootprint(
        dpdx(input.rest), dpdy(input.rest),
        cross(dpdx(input.world), dpdy(input.world)),
    );
}

fn water_departure(input: VertexOut, offset: vec2<f32>, centre: CascadeMotion) -> CascadeMotion {
    let rest = input.rest + offset;
    let row = surface_pixel(rest, input.body);
    // Keep an edge's advection tied to its own body, not the neighbour beyond it.
    if !row.owned { return CascadeMotion(centre.departure + offset, centre.second + offset,
        centre.drift, centre.blend, centre.blend_rate, centre.second_drift); }
    return cascade_motion(rest, row.current, row.track, water.carriage.w, water.carriage.y);
}
