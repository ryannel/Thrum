    // Centre the triangles crossing the lens on the resolved water
    // column. Fit the lateral slope across the near plane and the
    // longitudinal slope over one near distance, even on a steep pitch.
    // Both cuts use this fit. Leave the material motion above alone.
    if RIVER_LENS && !sea && !use_surf && water.long_covariance[1].w >= 0.0 {
        let plane = river_near_plane();
        let eye = view.camera_xyz_time.xyz;
        let near = -dot(plane, vec4(eye, 1.0)) / length(plane.xyz);
        let m = view.view_proj;
        let forward = vec2(m[0].w, m[2].w);
        let centre = eye.xz + near * forward;
        let offset = world.xz - centre;
        let distance = max(max(abs(offset.x), abs(offset.y)), abs(world.y - eye.y));
        let reach = vertex.z + near;
        let id = surface_body(body);
        if distance < 2.0 * reach && near > 0.0 && length(forward) > 0.001
            && map.bodies[id].layers.x == 2u && river_refinement(centre, id, vertex.z) == 1.0 {
            let axis = normalize(forward);
            let across = vec2(axis.y, -axis.x);
            let half = near / length(vec3(m[0].x, m[1].x, m[2].x));
            let left = centre - half * across;
            let right = centre + half * across;
            let a = river_column_level(left, vertex.z, surface_vertex(left, body));
            let b = river_column_level(right, vertex.z, surface_vertex(right, body));
            let datum = river_column_level(centre, vertex.z, surface_vertex(centre, body));
            let back = centre - near * axis;
            let behind = river_column_level(back, vertex.z, surface_vertex(back, body));
            let along = (datum - behind) * dot(offset, axis) / near;
            let height = datum + along + (b - a) * dot(offset, across) / (2.0 * half);
            world.y = mix(height, world.y, smoothstep(reach, 2.0 * reach, distance));
            clip = river_clip(world);
        }
    }
