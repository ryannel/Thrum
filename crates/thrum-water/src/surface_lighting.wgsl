    // The cascades store derivatives in rest coordinates. The drawn horizontal
    // map compresses crests and stretches troughs; both normal and covariance
    // must be carried through the inverse of the summed horizontal Jacobian.
    var determinant=max(0.05,differential.x*differential.z-differential.y*differential.y);
    let crest_weight = 1.0 - smoothstep(2.0, 14.0, max(length(dx), length(dy)));
    if water.crest_now.anchor_gain.w > 0.0 && !hollow_surface {
        slope += crest_weight * input.crest_slope;
    }
    slope=vec2(slope.x*differential.z-slope.y*differential.y,slope.y*differential.x-slope.x*differential.y)/determinant;
    let a=differential.z;let b=-differential.y;let c=differential.x;
    covariance=vec3(
        a*a*covariance.x+2.0*a*b*covariance.y+b*b*covariance.z,
        a*b*covariance.x+(a*c+b*b)*covariance.y+b*c*covariance.z,
        b*b*covariance.x+2.0*b*c*covariance.y+c*c*covariance.z)/(determinant*determinant);
    if use_sheet_normal {
        // Interpolate normals of the displaced rest sheet before adding the
        // fine ripple slopes. The depth test still selects the nearest branch.
        let up = select(-surf_normal, surf_normal, surf_normal.y >= 0.0);
        slope += -up.xz / max(up.y, length(up) * 0.03 + 1e-20);
    }
    if water.crest_now.anchor_gain.w > 0.0 {
        if !hollow_surface {
            let map = mix(vec3(1.0,0.0,1.0), input.crest_map, crest_weight);
            let det = max(0.12, map.x * map.z - map.y * map.y);
            let ca = map.z / det;
            let cb = -map.y / det;
            let cc = map.x / det;
            slope = vec2(ca * slope.x + cb * slope.y, cb * slope.x + cc * slope.y);
            covariance = vec3(
                ca*ca*covariance.x + 2.0*ca*cb*covariance.y + cb*cb*covariance.z,
                ca*cb*covariance.x + (ca*cc+cb*cb)*covariance.y + cb*cc*covariance.z,
                cb*cb*covariance.x + 2.0*cb*cc*covariance.y + cc*cc*covariance.z);
            determinant *= det;
        }
    }
    var whitewater=vec4(0.0);
    if FOAM_ENABLED {
        if SURF_CACHE_ENABLED && input.surf_weight > 0.0 {
            // The power input varies smoothly between the mesh nodes, but
            // limiting it at those nodes smears distant foam onto deep water.
            // Apply the same cap once here using the fragment's mapped bed.
            let cap = 0.15 * max(0.0, row.level - row.bed + row.swash);
            let long_loss = max(0.0, input.surf_normal_variance.w - cap * cap * input.surf_weight);
            row.loss = mix(row.loss, row.loss_without_long, input.surf_weight)
                + long_loss;
        }
        var face = input.breaking_face_weight;
        var distant = 0.0;
        if SURF_SHORE_GRID_ENABLED {
            let distance = abs(input.world.xz - view.camera_xyz_time.xz);
            distant = smoothstep(80.0, 140.0, max(distance.x, distance.y));
            if distant > 0.0 {
                face = mix(face, surf_shore_face(input.world.xz), distant);
            }
        }
        let up = abs(sheet_area.y) / max(length(sheet_area), 1e-20);
        let incline = (1.0 - smoothstep(0.52, 0.92, up)) * smoothstep(0.004, 0.042, row.loss);
        let folded = !faces_camera && view.camera_xyz_time.y > row.level;
        whitewater=foam_surface(input.world,input.rest,row,max(length(dx),length(dy)),determinant,
            face, select(0.0, incline, input.surf_weight > 0.0), folded, distant);
        covariance*=1.0-0.65*whitewater.w;
    }
    let variance=max(0.0,covariance.x+covariance.z);
    let n=normalize(vec3(-slope.x,1.0,-slope.y));
    let v=normalize(view.camera_xyz_time.xyz-input.world);
    var screen_motion=(input.previous.xy/input.previous.w-input.current.xy/input.current.w)*vec2(0.5,-0.5)*view_aux.viewport_inv_viewport.xy;
    if water.level_dt_reset.z>0.5 {screen_motion=vec2(65504.0);}
    let foam_below = 1.0 - (1.0 - whitewater.y) * (1.0 - 0.65 * whitewater.x);
    let under = water_underside(input, n, v, variance, foam_below);
    if under.a == 1.0 {
        return Output(under, screen_motion, 1.0);
    }
    let nv=max(dot(n,v),0.001);
    // GGX's perceptual roughness is sqrt(alpha); alpha is the RMS unresolved slope.
    let roughness=clamp(pow(max(variance,0.000004),0.25),0.045,0.8);
    let reflected=reflected_sky(slope,covariance,v);
    let fresnel=clamp(reflected.w,0.0,1.0);
    // A dielectric interface splits the reflected and transmitted paths by R.
    // The environment lends its filtered radiance; its opaque-material DFG is not R.
    let paths=water_optical_paths(row,input.world,vec2<u32>(input.clip.xy),n,v,variance,reflected.rgb,fresnel,hollow_surface);
