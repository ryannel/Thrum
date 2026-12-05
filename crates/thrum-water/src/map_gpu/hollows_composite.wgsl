    if hollow_surface {
        // Integrate the shallowest optical path over its projected pixel.
        // Bound the footprint so a vertical prop next to a puddle cannot
        // feather the whole surface through the difference in bed depth.
        opacity = smoothstep(0.0, contact_width, paths.edge_depth);
    }
