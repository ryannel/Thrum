    let row=surface_vertex(rest,body);
    var f: Field;
    var before = vec3(0.0);
    let has_history = track_history && water.level_dt_reset.z == 0.0;
    var surf_weight = 0.0;
    var surf_normal = vec3(0.0);
    var surf_variance = 0.0;
    let transformed = surf_current(index);
    let local=vertex.xy/vertex.z;
    let use_surf = SURF_CACHE_ENABLED && transformed.w > 0.0;
    if sea && max(abs(local.x),abs(local.y))>=f32(sea_grid_radius(vertex.z)) {
        let transition = 2.0;
        let coarse = local / transition;
        let spacing = vertex.z * transition;
        let p = anchor + floor(coarse) * spacing;
        let q = anchor + ceil(coarse) * spacing;
        let fraction = fract(coarse);
        let blend = select(0.5, max(fraction.x, fraction.y), SURF_CACHE_ENABLED);
        let ap = surface_vertex(p, body);
        let a = field_at(p, spacing, ap);
        f = a;
        if has_history { before = accepted_displacement(p, spacing, ap, use_surf); }
        if blend > 0.0 && any(q != p) {
            let bp = surface_vertex(q, body);
            let b = field_at(q, spacing, bp);
            f = add_field(add_field(Field(vec4(0.0), vec4(0.0), vec4(0.0)), a, 1.0 - blend), b, blend);
            if has_history { before = mix(before, accepted_displacement(q, spacing, bp, use_surf), blend); }
            if use_surf {
                f = add_field(f, long_at(p, spacing), -(1.0 - blend) * ap.gains.x);
                f = add_field(f, long_at(q, spacing), -blend * bp.gains.x);
            }
        } else if use_surf {
            f = add_field(f, long_at(p, spacing), -ap.gains.x);
        }
    } else {
        f = field_at(rest, vertex.z, row);
        if has_history { before = accepted_displacement(rest, vertex.z, row, use_surf); }
        if use_surf { f = add_field(f, long_at(rest, vertex.z), -row.gains.x); }
    }
    if use_surf {
        surf_weight = 1.0;
        let short = surf_short_weights(index);
        f.displacement = short.x * f.displacement + vec4(transformed.xyz, 0.0);
        f.velocity *= short.x;
        let previous_sample = surf_previous(index);
        before = short.y * before + previous_sample.xyz;
        surf_variance = previous_sample.w;
        if sea { surf_normal = sea_surf_normal(index, local, vertex.z); }
    }
    let wake=wake_at(rest,0.0);
    f.displacement.y+=wake.x;
    f.velocity.y+=wake.w;
    var world=vec3(rest.x+f.displacement.x,row.level+f.displacement.y,rest.y+f.displacement.z);
    // Infinite final edge: clamp reverse-Z to the far plane, preserving the horizon.
    if sea && max(abs(vertex.x),abs(vertex.y))>=524288.0 {world=vec3(anchor.x+vertex.x*100.0,row.level,anchor.y+vertex.y*100.0);}
    if has_history { before.y += accepted_wake_height(rest); }
    var old_world = vec3(rest.x, row.previous_level, rest.y) + before;
    if sea && max(abs(vertex.x), abs(vertex.y)) >= 524288.0 {
        old_world = vec3(world.x, row.previous_level, world.z);
    }
    var crest_map = vec3(1.0,0.0,1.0);
    var crest_slope = vec2(0.0);
    let basin = is_basin(body);
    if water.crest_now.anchor_gain.w > 0.0 {
        let support = crest_support(rest, row, water.crest_now);
        crest_map = crest_map_differential(world.xz, water.crest_now, support);
        crest_slope = crest_height_gradient(rest, f.displacement.y, f.slope.xy, row, water.crest_now, support, basin);
        world += crest_shift(world, rest, row, row.level, water.crest_now, basin);
    }
    if water.crest_before.anchor_gain.w > 0.0 {
        old_world += crest_shift(old_world, rest, row, row.previous_level, water.crest_before, basin);
    }
    var clip=view.view_proj*vec4(world,1.0);clip.z=max(clip.z,0.0000001);
    let current=view.unjittered_view_proj*vec4(world,1.0);
    let previous=view.previous_view_proj*vec4(old_world,1.0);
    // A coarsely drawn crest still carries its breaking-face cue over the
    // foam-window blend. Fade it once the mesh also loses the crest itself.
    let resolved_face = 1.0 - smoothstep(2.0, 16.0, vertex.z);
