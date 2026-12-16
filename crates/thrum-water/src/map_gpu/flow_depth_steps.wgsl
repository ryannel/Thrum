        let river_id = surface_body(input.body);
        let play = water.long_covariance[1].w > 0.0 &&
            play_ray(transformed, river_submerged(vec2<i32>(input.clip.xy)),
                view.camera_xyz_time.y, row.level, direction,
                map.flow_layers[river_id].x, map.bodies[river_id].layers.w);
        let has_chop = any(row.flow_gains > vec2(0.0));
        // The sub-metre bands use a bounded refinement at bank angles,
        // where the raster already has the chart's standing relief.
        work.play=play;
        work.chop=has_chop;
        let limit = select(12u, 5u, has_chop);
        for (var i = 0u; i < limit; i++) {
            let shift = fma(direction, vec2(height), origin);
            if abs(height) > max(0.25, water.heights.x) { work.reason = 5u; break; }
