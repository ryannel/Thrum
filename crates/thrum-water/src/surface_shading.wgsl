    var departure_dx: vec2<f32>;
    var departure_dy: vec2<f32>;
    var second_dx: vec2<f32>;
    var second_dy: vec2<f32>;
    if use_projected_footprint {
        if row.track.w == 0.0 && all(row.current == vec2(0.0)) && !footprint_has_joins(row) {
            departure_dx = dx;
            departure_dy = dy;
            second_dx = dx;
            second_dy = dy;
        } else {
            let mx = water_departure(input, dx, motion);
            let my = water_departure(input, dy, motion);
            departure_dx = mx.departure - motion.departure;
            departure_dy = my.departure - motion.departure;
            second_dx = mx.second - motion.second;
            second_dy = my.second - motion.second;
        }
    } else {
        departure_dx = dpdx(motion.departure);
        departure_dy = dpdy(motion.departure);
        second_dx = dpdx(motion.second);
        second_dy = dpdy(motion.second);
    }
    if !row.owned || inside_hull(input.world) { discard; }
    let surf_normal = input.surf_normal_variance.xyz;
    let use_sheet_normal = SURF_CACHE_ENABLED && input.surf_weight >= 0.999
        && dot(surf_normal,surf_normal) > 1e-8;
    // Select a cache only for spatial coverage. Hardware filters each layer
    // over the ellipse; its longest side never selects a level or mip.
    let cache_lod=long_lod(input.rest,1.0);let low_cache=u32(floor(cache_lod));
    var slope=vec2(0.0);
    let gain=tail_gain(row);
    let tail=water.lengths.w*0.5*gain*gain;
    let wake_xx=dot(vec2(wake_dx.x,wake_dy.x),vec2(wake_dx.x,wake_dy.x));
    let wake_xz=wake_dx.x*wake_dx.y+wake_dy.x*wake_dy.y;
    let wake_zz=dot(vec2(wake_dx.y,wake_dy.y),vec2(wake_dx.y,wake_dy.y));
    var covariance=vec3(tail,0.0,tail)+vec3(wake_xx,wake_xz,wake_zz)/12.0;
    var film_rest=input.rest;
    var film_dx=dx;
    var film_dy=dy;
    if PLUNGING_SURF && use_sheet_normal {
        // The panel rest grid slides tangentially past material.
        // Pull the pixel footprint into material coordinates, and the
        // evaluated high-frequency gradient and variance back to rest.
        let axis=vec2(water.long_covariance[2].w,water.long_covariance[3].w);
        let offset_label=input.crest_map;
        let x=vec2(1.,0.)+axis*offset_label.y;
        let z=vec2(0.,1.)+axis*offset_label.z;
        let into_material=mat2x2(x,z);
        film_rest+=axis*offset_label.x;
        film_dx=into_material*dx;
        film_dy=into_material*dy;
        let fine=fine_slopes(motion.departure+axis*offset_label.x,
            into_material*departure_dx,into_material*departure_dy,tail);
        let residual=vec3(tail,0.,tail)-fine.resolved;
        let c=mat2x2(residual.xy,residual.yz);
        slope+=transpose(into_material)*fine.slope;
        covariance+=vec3(dot(x,c*x),dot(x,c*z),dot(z,c*z))-vec3(tail,0.,tail);
    }
    var differential=vec3(1.0,0.0,1.0);
    let fade=long_fade(input.rest);
    var long_mean=vec2(0.0);var long_second=vec3(0.0);var long_differential=vec3(0.0);
    // A lake without swell leaves this out, and below it each band of chop that its fetch cannot raise.
    if !use_sheet_normal && row.gains.x > 0.0 {
        let shortened = long_max_level() < 7u;
        if !shortened || fade > 0.0 {
            for(var side=0u;side<2u;side++) {
                let level=min(low_cache+side,long_max_level());let scale=128.0*water.cache[level].z;
                let uv=(input.rest-water.cache[level].xy)/scale;
                let m=filtered_layer(long_field,bounded,uv,dx/scale,dy/scale,i32(level*5u));
                let w=select(1.0-fract(cache_lod),fract(cache_lod),side==1u);
                long_mean+=w*m.slope;
                long_second+=w*(m.second+water.long_covariance[level].xyz);
                long_differential+=w*m.differential;
            }
        }
        if shortened {
            let full_covariance = vec3(water.cache[2].w, water.cache[3].w, water.cache[4].w);
            long_second = mix(full_covariance, long_second, fade);
        }
        slope=row.gains.x*fade*long_mean;
        covariance+=row.gains.x*row.gains.x*(long_second-fade*fade*vec3(long_mean.x*long_mean.x,long_mean.x*long_mean.y,long_mean.y*long_mean.y));
        differential+=row.gains.x*fade*long_differential;
    }
    // Plane gather only. At normal incidence the transmitted direction
    // turns by (1 - 1/1.333) times the facet slope. Project the angular
    // variance to the bed and filter its displacement by each band's
    // geometric mean wave number. Keep the full slope for lighting.
    var decorrelated=vec2(0.);
    let spread=0.25*max(0.,row.level-row.bed);
    let refraction_variance=spread*spread*max(0.,0.5*(covariance.x+covariance.z));
    // Transfer only resolved tail power out of the statistical lobe.
    // Includes ripples carried by a current on either side of its
    // periodic renewal. The folded sheet uses its own material map.
    // At the lowest Surface detail setting this band stays entirely
    // in the covariance, with no change to total slope energy.
    if !(PLUNGING_SURF && use_sheet_normal) && tail>0.0 && water.overlay.w>=3u {
        var fine=fine_slopes(motion.departure,departure_dx,departure_dy,tail);
        if motion.blend<1.0 {
            let other=fine_slopes(motion.second,second_dx,second_dy,tail);
            let f=motion.blend;
            fine.slope=mix(other.slope,fine.slope,f);
            fine.resolved=other.resolved*(1.0-f)*(1.0-f)+fine.resolved*f*f;
        }
        let k_tail=256.*3.14159265/water.lengths.z;
        decorrelated+=fine.slope*(1.-exp(-.5*refraction_variance*k_tail*k_tail));
        slope+=fine.slope;
        covariance-=fine.resolved;
    }
    slope+=wake_slope;
    let storm = select(crest_weight(input.rest, row.level - row.bed, row.gains.x, water.crest_now),
        0.0, SURF_CACHE_ENABLED) * smoothstep(0.62, 1.0, water.crest_now.anchor_gain.w);
    var lower_k=0.314159265; // TAU / the 20 m long-wave split.
    for(var band=0u;band<3u;band++) {
        let scale=water.lengths[band];
        let upper_k=256.*3.14159265/scale;
        let gain=row.gains[band+1u];
        if gain<=0.0 { lower_k=upper_k; continue; }
        let layer=i32(band*5u);
        let first=filtered_layer(cascades,periodic,motion.departure/scale,departure_dx/scale,departure_dy/scale,layer);
        var m=resolved_wind(first,band,departure_dx,departure_dy,scale);
        if motion.blend < 1.0 {
            let other = filtered_layer(cascades,periodic,motion.second/scale,second_dx/scale,second_dy/scale,layer);
            let ambient=resolved_wind(other,band,second_dx,second_dy,scale);
            m = FilteredLayer(mix(ambient.slope,m.slope,motion.blend),
                mix(ambient.second,m.second,motion.blend),mix(ambient.differential,m.differential,motion.blend));
        }
        // Over an exposed Gale face, keep the short chop in the
        // BRDF's unresolved slopes so it doesn't dominate the face normal.
        let resolved_share = 1.0 - storm * select(select(0.0, 0.32, band == 1u), 0.82, band == 2u);
        let mean = resolved_share * m.slope;
        decorrelated+=gain*mean*(1.-exp(-.5*refraction_variance*lower_k*upper_k));
        lower_k=upper_k;
        slope += gain * mean;
        covariance += gain * gain * (m.second - vec3(mean.x * mean.x, mean.x * mean.y, mean.y * mean.y));
        differential+=gain*m.differential;
    }
