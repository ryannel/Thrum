    // The cascades store derivatives in rest coordinates. The drawn horizontal
    // map compresses crests and stretches troughs; both normal and covariance
    // must be carried through the inverse of the summed horizontal Jacobian.
    var determinant=max(0.05,differential.x*differential.z-differential.y*differential.y);
    let crest_weight = 1.0 - smoothstep(2.0, 14.0, max(length(dx), length(dy)));
    if !SURF_CACHE_ENABLED && water.crest_now.anchor_gain.w > 0.0 && !hollow_surface {
        slope += crest_weight * input.crest_slope;
    }
    slope=vec2(slope.x*differential.z-slope.y*differential.y,slope.y*differential.x-slope.x*differential.y)/determinant;
    let reduced=vec2(decorrelated.x*differential.z-decorrelated.y*differential.y,
        decorrelated.y*differential.x-decorrelated.x*differential.y)/determinant;
    let a=differential.z;let b=-differential.y;let c=differential.x;
    covariance=vec3(
        a*a*covariance.x+2.0*a*b*covariance.y+b*b*covariance.z,
        a*b*covariance.x+(a*c+b*b)*covariance.y+b*c*covariance.z,
        b*b*covariance.x+2.0*b*c*covariance.y+c*c*covariance.z)/(determinant*determinant);
    var frame = mat3x3(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0));
    if PLUNGING_SURF && use_sheet_normal {
        frame = wave_frame(normalize(surf_normal), input.rest_tangent_x, input.rest_tangent_z);
        // Carry the short-wave gradient and its second moment through
        // the inverse transpose of the local material-to-tangent map.
        let ux=dot(input.rest_tangent_x,frame[0]);
        let uz=dot(input.rest_tangent_x,frame[2]);
        let vx=dot(input.rest_tangent_z,frame[0]);
        let vz=dot(input.rest_tangent_z,frame[2]);
        let jac=ux*vz-uz*vx;
        if jac>0.0 {
            let ax=vec2(vz,-uz)/max(jac,0.25);
            let az=vec2(-vx,ux)/max(jac,0.25);
            let c=mat2x2(covariance.xy,covariance.yz);
            covariance=vec3(dot(ax,c*ax),dot(ax,c*az),dot(az,c*az));
            slope=vec2(dot(ax,slope),dot(az,slope));
        }
    } else if use_sheet_normal {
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
    var screen_motion=(input.previous.xy/input.previous.w-input.current.xy/input.current.w)*vec2(0.5,-0.5)*view_aux.viewport_inv_viewport.xy;
    if water.level_dt_reset.z>0.5 {screen_motion=vec2(65504.0);}
    var whitewater=vec4(0.0);
    // Resolved bubble slopes, relative thickness and wet reflection share.
    var grain=vec4(0.0);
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
        // Project the motion since the last accepted frame onto the
        // material sheet. A reset carries no motion sample.
        var travel = 0.0;
        if PLUNGING_SURF && !RUNUP_SURF && use_sheet_normal
            && water.level_dt_reset.z <= 0.5 && input.previous.w > 0.0 {
            travel = length(film_dx * screen_motion.x + film_dy * screen_motion.y);
        }
        let material=vec4(film_rest,max(length(film_dx),length(film_dy)),travel);
        whitewater=foam_surface(input.world,input.rest,material,row,dx,dy,determinant,
            face, select(0.0, incline, input.surf_weight > 0.0), folded, distant,&grain);
        if PLUNGING_SURF && input.surf_weight > 0.0 {
            // The transported stock rides on the free surface. A lip may
            // overhang a completely aerated patch without carrying its foam.
            let datum=select(row.level,max(row.level,row.bed),RUNUP_SURF);
            let above = smoothstep(0.07, 0.87, input.world.y - datum);
            let separated = max(above, incline);
            let tip = smoothstep(0.04, 0.74, face);
            let contact = 1.0 - separated * (1.0 - tip);
            let film = whitewater.y * mix(0.035, 1.0, max(tip, contact));
            whitewater = vec4(whitewater.x * contact, film, whitewater.zw);
        }
        covariance*=1.0-0.65*whitewater.w;
        // The long-lived slick damps incoming ripples. Only the part
        // still holding entrained air also carries overturning short waves.
        let power=(1.-exp(-AIR_OPACITY*whitewater.x))*smoothstep(0.004,0.05,whitewater.w);
        if power>0. && !use_sheet_normal {
            let r=foam_agitation(input.world.xz,row.current,max(length(dx),length(dy)),0.028*power);
            slope+=r.xy;
            covariance.x+=r.z;
            covariance.z+=r.z;
        }
    }
    let variance=max(0.0,covariance.x+covariance.z);
    let n=frame * normalize(vec3(-slope.x,1.0,-slope.y));
    let v=normalize(view.camera_xyz_time.xyz-input.world);
    let foam_below = 1.0 - (1.0 - whitewater.y) * (1.0 - bubble_return(AIR_OPACITY * whitewater.x));
    let under = water_underside(input, n, v, variance, foam_below);
    if under.a == 1.0 {
        return Output(under, screen_motion, 1.0);
    }
    let nv=max(dot(n,v),0.001);
    // GGX's perceptual roughness is sqrt(alpha); alpha is the RMS unresolved slope.
    let roughness=clamp(pow(max(variance,0.000004),0.25),0.045,0.8);
    var passage:SkyPassage;
    let l=environment_sun_direction();
    let sky_light=environment_diffuse(vec3(0.0,1.0,0.0));
    var sun_visibility: f32;
    if hollow_surface {
        sun_visibility = point_sun_visibility_footprint(input.world);
    } else {
        sun_visibility = point_sun_visibility(input.world);
    }
    let incident_beam=water_sun(input.world)*sun_visibility;
    var sunlight=incident_beam;
    var foam_beam=incident_beam;
    var incident=sky_light+incident_beam*max(l.y,0.0);
    if PLUNGING_SURF && use_sheet_normal {
        let axis=vec2(water.long_covariance[2].w,water.long_covariance[3].w);
        let window=sky_window(axis,input.rest_tangent_x,input.rest_tangent_z,input.crest_slope);
        // A finite solar disc, half an angular quantization step and the
        // unresolved slope variance of the edge as seen from this pixel.
        let spread=sqrt(variance+0.01081*0.01081);
        sunlight *= sky_fraction(window,l,spread);
        // A glint needs an uninterrupted path through air. Light scattered
        // by the bulk also arrives through the opposing sheet. Estimate
        // its slant depth from the measured second face where available,
        // falling back to one RMS elevation over the trough.
        let support=length(input.exit_plane.xyz);
        let separation=2.0*input.exit_plane.w/max(0.001,support-input.exit_plane.w);
        let gap=mix(water.scatter.w+max(0.,row.level-input.world.y),separation,smoothstep(0.05,0.98,support));
        let cosine=sqrt(1.0-(1.0-l.y*l.y)/(1.333*1.333));
        let direct=sky_fraction(window,l,max(spread,0.5));
        let through=sheet_transmission(gap/cosine)*(1.0-water_fresnel(max(l.y,0.0)));
        incident=sky_light+incident_beam*max(l.y,0.0)*mix(through,vec3(1.),direct);
        // A highlight needs a clear solar disc, but whitewater also
        // receives the light transmitted by the roof. Apply the second
        // Fresnel loss on leaving that same locally parallel sheet.
        let escape=through*(1.-water_fresnel(max(l.y,0.)));
        foam_beam=mix(incident_beam*escape,incident_beam,sky_fraction(window,l,spread));
        passage.window=window;
        passage.width=sqrt(0.01081*0.01081+variance/f32(max(2u,water.overlay.w)));
        passage.water_light=incident*water.scatter.rgb/3.14159265;
        passage.attenuation=sheet_transmission(gap);
    }
    var h:Hollow;
    var opposite_variance=0.;
    if CAVITY_NODES>0u && PLUNGING_SURF && OPTICS_ENABLED && use_sheet_normal && water.overlay.w>=4u {
        h=hollow_at(input.world,frame[1]);
        let bands=vec3(water.recovery[0].w,water.recovery[1].w,water.recovery[2].w);
        opposite_variance=tail+0.5*dot(bands,row.gains.yzw*row.gains.yzw)+0.5*variance;
    }
    var reflected=reflected_sky(slope, covariance, transpose(frame) * v, frame,passage);
    let fresnel=clamp(reflected.w,0.0,1.0);
    if h.support>0. {
        let ray=reflect(-v,n);
        let wall=first_wall(h,ray,1.);
        if wall.weight>0. {
            let footprint=sqrt(max(1.e-6,variance));
            let cover=wall.weight*smoothstep(0.,2.*footprint,-dot(ray,wall.normal));
            let bounce=across_hollow(input.world,ray,wall,row.level,opposite_variance,l,incident_beam,incident);
            reflected=vec4(mix(reflected.rgb,bounce*fresnel,cover),fresnel);
        }
    }
    // A dielectric interface splits the reflected and transmitted paths by R.
    // The environment lends its filtered radiance; its opaque-material DFG is not R.
    let bent_n=select(normalize(vec3(-slope.x+reduced.x,1.,-slope.y+reduced.y)),n,use_sheet_normal||hollow_surface);
    let paths=water_optical_paths(row,input.world,vec2<u32>(input.clip.xy),n,v,covariance,reflected.rgb,fresnel,hollow_surface,input.body,bent_n);
