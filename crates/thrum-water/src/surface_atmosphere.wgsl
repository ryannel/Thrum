    // Slot zero carries the open sea, including the horizon skirt.
    // The last ring closes a planar mesh at infinity. Its far points
    // are still water hits and cannot see sky behind the cloud deck.
    var air: EnvironmentAerial;
    if input.body==0u {
        air=environment_aerial_volume(input.world,uv);
    } else {
        air=environment_aerial(input.world,uv);
    }
    let colour=(light*air.transmission+air.scatter)*environment_storage_scale();
    var opacity=surface_opacity(row,input.world,v.y);
    if OPTICS_ENABLED { opacity=smoothstep(0.0,OPAQUE_WATER_DEPTH,paths.edge_depth); }
