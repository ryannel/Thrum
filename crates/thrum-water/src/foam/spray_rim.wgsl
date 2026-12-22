// A moving line of contact samples the wind waves once per launch.
// Resolve down to the spacing of the jet samples. Shorter ripples do
// not set the direction of a whole parcel.
fn strike_slope(hit: vec2<f32>, row: MapAnswer, age: f32) -> vec2<f32> {
    let current = row.row.water.yz;
    let track = map_wave_track(hit, row.body, current);
    let motion = cascade_motion(hit, current, track, water.carriage.w - age, water.carriage.y);
    let gains = limit_gains(row.row.gains, row.row.water.x - row.bed, water.heights,
        map.swash.x, map.origin_spacing_margin.w);
    let spacing = FOAM_SPACING[0] / f32(JET_SAMPLES);
    var slope = vec2(0.);
    for (var band = 0u; band < 3u; band++) {
        let gain = gains[band + 1u];
        let height = water.heights[band + 1u];
        if gain * height <= 0. { continue; }
        let extent = water.lengths[band];
        let lod = clamp(round(log2(256. * spacing / extent)), 0., 8.);
        let col = carried_column(motion, extent, band, lod,
            CarriageGradient(COLUMN_IDENTITY, COLUMN_IDENTITY, vec2(0.)));
        // A presentation can arrive after impact. Predict the slope at
        // contact from its quadrature, the horizontal orbital velocity.
        // Approximate each band by its RMS wave number (slope / height).
        var rise = col.wave.slope;
        let scaled_height = 0.25 * height * foam_settings.camera.w;
        if scaled_height > 0. {
            let k = sqrt(foam_settings.jacobian_variance[band + 1u]) / scaled_height;
            let omega = sqrt(9.81 * k);
            let turn = omega * (water.cache[5u + band].w - age);
            rise = rise * cos(turn) + (omega / 9.81) * sin(turn) * col.wave.velocity.xz;
        }
        slope += cascade_world_slope(rise, col.differential, gain);
    }
    return slope;
}

fn strike_parcel(hit: vec2<f32>, row: MapAnswer, age: f32, seed: f32) -> SprayParcel {
    let slope = strike_slope(hit, row, age);
    let normal = normalize(vec3(-slope, 1.));
    let incident = vec3(surf.transect.zw * surf.strike.w, -surf.jet.x);
    let speed = length(incident);
    let approach = max(0., -dot(incident, normal));
    let tangent = incident.xy + approach * normal.xy;
    let heading = select(surf.transect.zw, tangent / max(1e-6, length(tangent)), length(tangent) > 1e-6);
    // The fan stores the normal speed in quarter metres per second.
    // Allocate the remaining energy along the receiving surface.
    let bins = min(round(4. * approach), min(62., floor(4. * speed)));
    let kick = 0.25 * bins;
    let travel = sqrt(max(0., speed * speed - kick * kick));
    let forward = travel * heading + row.row.water.yz;
    let strength = row.row.gains.x * approach / speed;
    let h = row.row.water.x + surf.strike.z;
    return SprayParcel(vec4(hit.x, h, hit.y, foam_settings.hold.y - age),
        vec4(forward, strength, 384. + bins + seed));
}

// Resolve the narrow free edge that can pass between the coarser
// whitecap samples. The section clock recovers release times after
// a skipped presentation. Each lane owns one slot.
fn emit_rim(id:vec2<u32>){
    let time=foam_settings.hold.y;
    let impact=id.y>=RIM_SAMPLES;
    let life=spray_life(256.0);
    let step=life/f32(RIM_SAMPLES);
    let axis=surf.transect.zw;
    let along=vec2(-axis.y,axis.x);
    let origin=surf.transect.xy;
    let cell=FOAM_SPACING[0];
    let camera=foam_settings.camera.xy;
    let lane=floor(dot(camera-origin,along)/cell)+f32(id.x)-0.5*f32(foam_settings.window.x);
    let salt=(f32(id.y)+noise_hash(vec2(lane,f32(id.y))))*step;
    let born=select(floor((time-salt)/life)*life+salt,time,impact);
    // Keep an airborne packet tied to its release even as the camera
    // and short waves move. A window spans at most FOAM_SIDE lanes.
    let slot=RIM_START+id.y*u32(FOAM_SIDE)+(bitcast<u32>(i32(lane)) & u32(FOAM_SIDE-1));
    let old=foam_stocks.spray[slot];
    // Even at the fastest inlet rate the next swell is farther away
    // than a full flight. Retain the launch through its entire slot,
    // including the tail after a low fan has fallen back.
    let since=time-old.origin_time.w;
    let held=select(old.origin_time.w==born,since>=0.0 && since<MAX_FAN_LIFE,impact);
    if held && old.drift_cover_seed.w>=256.0 &&
       abs(dot(old.origin_time.xz-origin,along)-lane*cell)<0.5*cell*f32(FOAM_SIDE) {return;}
    foam_stocks.spray[slot]=SprayParcel(vec4(0.0),vec4(0.0));
    let sublane=f32(id.y)-f32(RIM_SAMPLES);
    let seed=noise_hash(vec2(lane,select(round(born/step),sublane,impact)));
    let fraction=select(seed,(sublane+seed)/f32(JET_SAMPLES),impact);
    let station=origin+along*((lane+fraction)*cell);
    var phase=0.0;
    for(var i=0u;i<foam_settings.banks.w;i++){
        let wave=surf_component(i);
        let raw=dot(wave.vector,station-camera)+wave.phase+wave.omega*(time-born);
        phase=incoming_pulse(wave,station,raw);
        if phase>=1.0 {break;}
    }
    if phase<1.0 {return;}
    let side=dot(station-origin,along);
    var change=vec3(0.);
    if SURF_RUNUP_ENABLED {
        change=inlet_shift(water.inlet,side,born-time);
        phase=1.+fract(phase-1.-change.x);
    }
    let period=SURF_TAU/surf.carrier.w;
    if impact {
        // Resolve the moving line of first contact independently of the
        // metre-wide foam cells. A lane fires once per incident wave,
        // at the measured position, with the incident speed components.
        let elapsed=fract(phase-1.0-surf.strike.x/period)*period;
        var age=elapsed;
        if SURF_RUNUP_ENABLED && water.inlet[3].x>0. {
            // The crest clock can run at half to 1.5 times real time.
            // Recover contact time so spray already in flight follows
            // gravity even as the next crest speeds up or slows down.
            let limit=MAX_FAN_LIFE;
            if elapsed>=1.5*limit {return;}
            age=min(limit,elapsed/(1.-period*change.z));
            for(var i=0u;i<2u;i++){
                let at=inlet_shift(water.inlet,side,-age);
                age=clamp(age-(age-elapsed+period*(at.x-change.x))/(1.-period*at.z),0.,limit);
            }
        }
        if age>=MAX_FAN_LIFE {return;}
        let hit=station+axis*surf.strike.y;
        let row=map_sample(hit);
        if !row.has_bed || row.body==NO_BODY {return;}
        if row.row.water.x+surf.strike.z<=row.bed {return;}
        foam_stocks.spray[slot]=strike_parcel(hit,row,age,seed);
        return;
    }
    let before=fract(surf.strike.x/period-(phase-1.0))*period;
    if before>period*0.5 {return;}

    let t=(phase-1.0)*surf.coarse.w;
    let at=section_tail(i32(floor(t)))+vec2(1,0);
    let a=textureLoad(breaker_section,at,0);
    let b=textureLoad(breaker_section,at+vec2(0,1),0);
    if min(a.z,b.z)<=0.0 {return;}
    var rim=mix(a,b,fract(t));
    let ripple=crest_ripple(station,phase-1.0,rim);
    rim.y+=ripple.x;
    rim.w+=ripple.y;
    let label=mix(textureLoad(breaker_section,at+vec2(1,0),0).x,
                  textureLoad(breaker_section,at+vec2(1,1),0).x,fract(t));
    let rest=station+axis*label;
    let answer=map_sample(rest);
    if !answer.has_bed || answer.body==NO_BODY {return;}
    let current=answer.row.water.yz;
    let depth=answer.row.water.x-answer.bed;
    let gains=limit_gains(answer.row.gains,depth,water.heights,map.swash.x,map.origin_spacing_margin.w);
    // Reconstruct the short motion on the same material label used to
    // draw the nose. Predict back to the release within this step.
    let track=map_wave_track(rest,answer.body,current);
    let motion=cascade_motion(rest,current,track,water.carriage.w,water.carriage.y);
    var displacement=vec3(0.0);
    var orbital=vec3(0.0);
    for(var band=0u;band<3u;band++){
        let gain=gains[band+1u];
        if gain*water.heights[band+1u]<=0.0 {continue;}
        let carried=carried_column(motion,water.lengths[band],band,0.0,
            CarriageGradient(COLUMN_IDENTITY,COLUMN_IDENTITY,vec2(0.0)));
        displacement+=gain*carried.wave.displacement;
        orbital+=gain*(carried.wave.velocity+vec3(0.0,carried.advection_rate,0.0));
    }
    let perturbation=displacement+(born-time)*orbital;
    let point=station+axis*rim.x+perturbation.xz;
    let h=answer.row.water.x+rim.y+perturbation.y;
    let water_below=map_sample(point);
    if !water_below.has_bed || water_below.body!=answer.body || h<=water_below.bed {return;}
    let v=axis*rim.z+current+orbital.xz;
    // Estimate lost coherence by comparing outward orbital speed and
    // air ram pressure with the minimum gravity-capillary phase speed.
    // This is a shedding model, not a resolved sheet instability.
    let shear=sqrt(1.225/1000.0)*length(v-foam_settings.time_wind.zw);
    let outward=max(0.0,shear+dot(orbital.xz,axis));
    let escape=max(0.0,1.0-sqrt(4.0*9.81*0.0728/1000.0)/max(1e-6,outward*outward));
    let strength=clamp(1.0-9.81*(h-water_below.bed)/(rim.z*rim.z),0.0,1.0)*gains.x*escape;
    if strength<0.015 {return;}
    let code=320.0+round(4.0*clamp(rim.w+orbital.y,-16.0,15.75))+seed;
    foam_stocks.spray[slot]=SprayParcel(vec4(point.x,h,point.y,born),vec4(v,strength,code));
}
