    // Resolve the river column at each vertex crossing the lens. The
    // near plane clips this sheet before fragment refinement can run.
    if RIVER_LENS && !sea && !use_surf && water.long_covariance[1].w >= 0.0 {
        let delta = abs(world - view.camera_xyz_time.xyz);
        let distance = max(max(delta.x, delta.y), delta.z);
        let id = surface_body(body);
        if distance < 2.0 * vertex.z && sampled_river(id) {
            let height = river_column_level(world.xz, vertex.z, surface_vertex(world.xz, body));
            world.y = mix(height, world.y, smoothstep(vertex.z, 2.0 * vertex.z, distance));
            clip = river_clip(world);
        }
    }
