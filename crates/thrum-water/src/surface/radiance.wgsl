    var light=paths.reflected;
    // Deep-water in-scatter, driven only by the shared hemispherical irradiance.
    let low_sun = 1.0 - smoothstep(0.14, 0.46, l.y);
    var transmitted=(incident*water.scatter.rgb/3.14159265)*paths.scatter;
    if OPTICS_ENABLED {
        transmitted+=paths.transmission*paths.behind;
    }
    // Air in the water scatters the transmitted path. Mixing it into
    // the outgoing sum would also absorb reflected sky and solar glitter.
    if FOAM_ENABLED && whitewater.x>0.0 {
        let ray = refract(-v, n, 1. / 1.333);
        let downward = max(0.08, -ray.y);
        // The lens uses the same stock, radius and rise distance. Stop
        // at the bed or an intervening solid when the layer is shallow.
        let depth = select(64. * AIR_SCALE, max(0., paths.edge_depth), OPTICS_ENABLED);
        let filling = 1. - exp(-depth / (2. * AIR_SCALE));
        let tau = AIR_OPACITY * whitewater.x * filling * (2. - filling);
        // For a thin sheet the mean scattering depth approaches half
        // its thickness. In a long column it approaches one scale height.
        // In dense plumes most returning light comes from shallower paths.
        let mean = AIR_SCALE * filling / (1. + tau);
        let loss = exp(-column_loss(downward) * mean);
        let cloud = incident * loss / 3.14159265;
        transmitted = mix(transmitted, cloud, bubble_return(tau));
    }
    light+=(1.0-fresnel)*transmitted;
    // Height in RMS-wave units and horizontal compression locate the thin
    // crest. Its extra in-scatter is bounded and uses the same lent irradiance
    // as the body; no independent light, pattern, or geometric sharpening.
    let relief=max(0.,input.world.y-row.level);
    let crest_height=relief/max(water.scatter.w,0.001);
    var crest=1.0-exp(-crest_height*max(0.0,1.0-determinant));
    if hollow_surface {
        // Interaction waves displace vertically and do not contribute to
        // the horizontal Jacobian. Use their resolved positive relief for
        // the shallow crest's broad in-scatter at grazing light.
        crest += 0.42 * low_sun * smoothstep(0.0003, 0.003, wake.x);
    }
    // Compression is dimensionless. A centimetre of chop over a
    // sheltered reach may be many wind-wave standard deviations high,
    // yet only a short segment of the viewing ray traverses that crest.
    // Bound the extra scattering by extinction on the actual relief,
    // and by the gathered path if a rock intercepts the ray first.
    var fraction=vec3(1.);
    if OPTICS_ENABLED && input.body!=0u && !hollow_surface && crest>0. {
        let ray=refract(-v,n,1./1.333);
        let distance=relief/max(0.1,abs(ray.y));
        fraction=1.-max(paths.transmission,sheet_transmission(distance));
    }
    let crest_light=(1.-fresnel)*fraction*crest;
    light+=incident*water.scatter.rgb*crest_light;
    // The Sun lights the crest even when the profile has no gathered optics.
    let forward = pow(max(dot(l, -v), 0.0), 8.0);
    light += crest_light * sunlight * vec3(0.024, 0.11, 0.088) * (forward * low_sun);
    if PLUNGING_SURF && OPTICS_ENABLED && use_sheet_normal {
        // Continue the refracted sightline to the opposite face of a
        // plunging jet. Its local exit plane was measured on the same
        // retarded section as the drawn surface. A ray that misses the
        // plane or reflects internally retains the deep-water path.
        let support = length(input.exit_plane.xyz);
        if support > 0.06 && h.support<1. {
            let exterior = input.exit_plane.xyz/support;
            let ray = refract(-v,n,1.0/1.333);
            let incidence = dot(exterior,ray);
            let cosine2 = 1.0-1.333*1.333*(1.0-incidence*incidence);
            if incidence>0.0 && cosine2>0.0 {
                let air=refract(ray,-exterior,1.333);
                let separation=2.0*input.exit_plane.w/max(0.001,support-input.exit_plane.w);
                let distance=separation/incidence;
                let attenuation=sheet_transmission(distance);
                let single=jet_scatter(ray,l,exterior,separation,distance,attenuation);
                let sky=environment_sky_radiance(air);
                let visibility=smoothstep(0.06,0.93,support)*smoothstep(0.0,0.075,air.y);
                // Replace a complete path only where the second interface
                // opens to the sky. At grazing incidence the Fresnel loss
                // hands the light back to the internal continuation.
                let visible=visibility*(1.0-water_fresnel(sqrt(cosine2)))*(1.-h.support);
                let jet=sky_light*water.scatter.rgb/3.14159265*(1.0-attenuation)
                    +incident_beam*single + sky*attenuation;
                light=mix(light,paths.reflected+(1.0-fresnel)*jet,visible);
            }
        }
        if h.support>0. {
            let ray=refract(-v,n,1./1.333);
            let wall=first_wall(h,ray,-1.);
            let incidence=dot(wall.normal,ray);
            if wall.weight>0. && incidence>0. {
                let separation=incidence*wall.travel;
                let attenuation=sheet_transmission(wall.travel);
                // In-plane Snell differential for entry normal rotation.
                let a=1.-nv/(1.333*max(0.001,-dot(n,ray)));
                let fan=0.5*variance*a*a;
                let rear=exit_wind(h,wall,ray,input.world,row.gains.yzw,max(length(dx),length(dy)),
                    fan,tail,max(0.,opposite_variance-0.5*variance));
                let single=jet_scatter(ray,l,rear.xyz,separation,wall.travel,attenuation);
                let exit=escape_cone(ray,rear.xyz,rear.w+fan);
                let sky=environment_sky_radiance(select(vec3(0.,1.,0.),exit.xyz,exit.w>0.));
                let facet=1.333*ray-l;
                let solar=through_sun(ray,rear.xyz,l,rear.w+fan*1.333*1.333/dot(facet,facet));
                let source=sky_light*water.scatter.rgb/3.14159265;
                let bounce=incident*water.scatter.rgb/3.14159265;
                let through=mix(bounce,sky,exit.w)+incident_beam*min(48.,solar);
                let jet=source*(1.-attenuation)+incident_beam*single+through*attenuation;
                light=mix(light,paths.reflected+(1.-fresnel)*jet,
                    wall.weight*smoothstep(0.,0.22,incidence));
            }
        }
    }
    if !hollow_surface {
        let local=transpose(frame);
        let sun_glint=solar_glitter(slope,covariance,local*v,local*l,water.long_covariance[5].w);
        // Preserve the solar trail but bound unresolved sub-pixel
        // flashes before they reach the half-float scene and history.
        light+=sunlight*min(48.,sun_glint);
    } else {
        let h=normalize(l+v);let nh=max(dot(n,h),0.0);let nl=max(dot(n,l),0.0);
        let a2=pow(roughness,4.0);let d=a2/(3.14159265*pow(nh*nh*(a2-1.0)+1.0,2.0));
        let gv=2.0*nv/(nv+sqrt(a2+(1.0-a2)*nv*nv));
        let gl=2.0*nl/(nl+sqrt(a2+(1.0-a2)*nl*nl));
        let fh=water_fresnel(max(dot(v,h),0.0));
        var glint = d*gv*gl*fh/(4.0*nv+0.00001);
        // Broaden the capillary lobe at grazing illumination so it
        // resolves the curved front over several pixels.
        let wide = max(a2, mix(0.0169, 0.0324, low_sun));
        let wd = wide / (3.14159265 * pow(nh*nh*(wide-1.0)+1.0, 2.0));
        let wg_v = 2.0*nv / (nv + sqrt(wide + (1.0-wide)*nv*nv));
        let wg_l = 2.0*nl / (nl + sqrt(wide + (1.0-wide)*nl*nl));
        glint = mix(glint, wd*wg_v*wg_l*fh/(4.0*nv+0.00001), mix(0.36, 0.70, low_sun));
        let peak=mix(0.25,0.0065,low_sun);
        light += sunlight * (glint / (1.0 + glint / peak));
    }
    let uv=input.clip.xy*view_aux.viewport_inv_viewport.zw;
    if FOAM_ENABLED {
        // The film is on the oriented free surface. Its sky view and
        // projected sunlight differ from the irradiance in a deep column.
        if whitewater.y>0.0 {
            var film_normal=n;
            if dot(grain.xy,grain.xy)>0.0 {
                film_normal=normalize(n-grain.x*frame[0]-grain.y*frame[2]);
            }
            let film=environment_diffuse(film_normal)+foam_beam*max(0.,dot(film_normal,l));
            let diffuse = film * froth(whitewater.z) * (1. + 0.40 * grain.z);
            var layer = diffuse;
            if grain.w > 0. {
                // A wet patch can reflect the boat as well as the sky.
                // Reuse the filtered path. The whole interface bounds
                // the specular energy that survives the bubble layer.
                let single = water_fresnel(abs(dot(film_normal, v)));
                let share = grain.w * min(1., 0.38 * single / max(0.05, fresnel));
                layer = (1. - share * fresnel) * diffuse + share * paths.reflected;
            }
            light = mix(light, layer, whitewater.y);
        }
    }
