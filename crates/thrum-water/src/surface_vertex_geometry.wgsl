    let row=surface_vertex(rest,body);
    var f: Field;
    var before = vec3(0.0);
    let has_history = track_history && water.level_dt_reset.z == 0.0;
    var surf_weight = 0.0;
    var tangent_x = vec3(1.0, 0.0, 0.0);
    var tangent_z = vec3(0.0, 0.0, 1.0);
    var surf_normal = vec3(0.0);
    var surf_variance = 0.0;
    var sheet_plane = vec4(0.0);
    var crest_map = vec3(1.0,0.0,1.0);
    let transformed = surf_current(index);
    // Normal taps and edge tests are relative to the ring centre.
    // Interpolate on the common quarter-metre-aligned lattice below.
    var local=vertex.xy/vertex.z;
    if SURF_CACHE_ENABLED && sea && vertex.z < 0.25 {
        let centre=vec2(water.long_covariance[6].w,water.long_covariance[7].w);
        local=(vertex.xy-centre)/vertex.z;
    }
    let use_surf = SURF_CACHE_ENABLED && transformed.w > 0.0;
    let edge = ring_edge(vertex.z, water.long_covariance[4].w>0.0);
    if sea && max(abs(local.x),abs(local.y))>=edge {
        let transition = 2.0;
        let spacing = vertex.z * transition;
        let coarse = vertex.xy / spacing;
        let p = anchor + floor(coarse) * spacing;
        let q = anchor + ceil(coarse) * spacing;
        let fraction = fract(coarse);
        let blend = select(0.5, max(fraction.x, fraction.y), SURF_CACHE_ENABLED);
        let ap = surface_vertex(p, body);
        let a = field_at_with_long(p, spacing, ap, !use_surf);
        f = a;
        if has_history { before = accepted_displacement(p, spacing, ap, use_surf); }
        if blend > 0.0 && any(q != p) {
            let bp = surface_vertex(q, body);
            let b = field_at_with_long(q, spacing, bp, !use_surf);
            f = add_field(add_field(Field(vec4(0.0), vec4(0.0), vec4(0.0)), a, 1.0 - blend), b, blend);
            if has_history { before = mix(before, accepted_displacement(q, spacing, bp, use_surf), blend); }
        }
    } else {
        f = field_at_with_long(rest, vertex.z, row, !use_surf);
        if has_history { before = accepted_displacement(rest, vertex.z, row, use_surf); }
    }
    if use_surf {
        surf_weight = 1.0;
        let short = surf_short_weights(index, PLUNGING_SURF);
        f.displacement = short.x * f.displacement + vec4(transformed.xyz, 0.0);
        f.velocity *= short.x;
        let previous_sample = surf_previous(index);
        before = short.y * before + previous_sample.xyz;
        surf_variance = previous_sample.w;
        if sea {
            let frame = sea_surf_frame(index, local, vertex.xyz, edge);
            surf_normal = frame.basis[1];
            if PLUNGING_SURF {
                sheet_plane = surf_exit_plane(index);
                tangent_x = frame.basis[0];
                tangent_z = frame.basis[2];
                crest_map=frame.label;
            }
        }
    }
    let wake=wake_at(rest,0.0);
    f.displacement.y+=wake.x;
    f.velocity.y+=wake.w;
    var world=vec3(rest.x+f.displacement.x,row.level+f.displacement.y,rest.y+f.displacement.z);
    // Infinite final edge: clamp reverse-Z to the far plane, preserving the horizon.
    let horizon = sea && max(abs(vertex.x), abs(vertex.y)) >= 524288.0;
    if horizon {world=vec3(anchor.x+vertex.x*100.0,row.level,anchor.y+vertex.y*100.0);}
    var previous_wake_height = 0.0;
    if has_history { previous_wake_height = accepted_wake_height(rest); }
    before.y += previous_wake_height;
    var old_world = vec3(rest.x, row.previous_level, rest.y) + before;
    if horizon {
        old_world = vec3(world.x, row.previous_level, world.z);
    }
    // Crest shifts and the section cache are mutually exclusive. Lend
    // this pair to the two horizon angles inside an overturning section.
    var crest_slope = vec2(0.0);
    if PLUNGING_SURF && use_surf && sea && dot(surf_normal,surf_normal)>1e-8 {
        crest_slope = surf_horizons(index);
    }
    let basin = is_basin(body);
    if !SURF_CACHE_ENABLED && water.crest_now.anchor_gain.w > 0.0 {
        let near = crest_contact(world.xz, water.crest_now);
        let contact = near.x;
        let support = crest_support(rest, row.level - row.bed, row.gains.x, water.crest_now, contact);
        crest_map = crest_map_differential(world.xz, water.crest_now, support);
        crest_slope = crest_height_gradient(rest, f.displacement.y, f.slope.xy, row, water.crest_now, support, contact, basin);
        let shift = crest_shift(world, rest, row, row.level, water.crest_now, support, contact, basin);
        if contact > 0.0 && contact < 1.0 {
            // The lift tapers across the band round a hull; its slope there
            // belongs to the drawn normal as much as the crest's own does.
            let step = min(0.01, 1.0 - contact);
            let after = crest_support(rest, row.level - row.bed, row.gains.x, water.crest_now, contact + step);
            let tapered = crest_shift(world, rest, row, row.level, water.crest_now, after, contact + step, basin);
            crest_slope += (tapered.y - shift.y) / step * near.yz;
        }
        world += shift;
    }
    if !SURF_CACHE_ENABLED && has_history && water.crest_before.anchor_gain.w > 0.0 {
        // The hulls move between accepted frames, and so does the band the
        // lift keeps clear round them. Recreate the prior position using the
        // hulls, wake and water level of that frame.
        let contact = crest_contact(old_world.xz, water.crest_before).x;
        let support = crest_support(rest, row.previous_level - row.bed, row.gains.x, water.crest_before, contact);
        old_world += crest_shift(old_world, rest, row, row.previous_level, water.crest_before, support, contact, basin);
    }
    var clip=view.view_proj*vec4(world,1.0);clip.z=max(clip.z,0.0000001);
    let current=view.unjittered_view_proj*vec4(world,1.0);
    let previous=view.previous_view_proj*vec4(old_world,1.0);
    // A coarsely drawn crest still carries its breaking-face cue over the
    // foam-window blend. Fade it once the mesh also loses the crest itself.
    let resolved_face = 1.0 - smoothstep(2.0, 16.0, vertex.z);
    if PROJECTED_WATER_FOOTPRINT && !horizon && !(PLUNGING_SURF && dot(surf_normal,surf_normal)>1e-8) {
        // The current field, wake and crest provide a local tangent of the
        // displaced sheet without changing the vertex or its history.
        let map_xz = mat2x2(crest_map.xy, crest_map.yz);
        let xz_x = map_xz * vec2(1.0 + f.slope.z, f.slope.w);
        let xz_z = map_xz * vec2(f.slope.w, 1.0 + f.velocity.w);
        let up = f.slope.xy + wake.yz + crest_slope;
        tangent_x = vec3(xz_x.x, up.x, xz_x.y);
        tangent_z = vec3(xz_z.x, up.y, xz_z.y);
    }
