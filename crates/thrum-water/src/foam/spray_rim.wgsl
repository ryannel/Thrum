// Resolve the narrow free edge that can pass between the coarser
// whitecap samples. A rolling history on the section clock gives the
// same releases after a skipped presentation. Each lane owns one slot.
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
    if !impact && old.origin_time.w==born && old.drift_cover_seed.w>=256.0 &&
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
        let code=384.0+round(4.0*clamp(surf.jet.x,0.25,15.5))+seed;
        var age=elapsed;
        if SURF_RUNUP_ENABLED && water.inlet[3].x>0. {
            // The crest clock can run at half to 1.5 times real time.
            // Recover contact time so spray already in flight follows
            // gravity even as the next crest speeds up or slows down.
            let limit=spray_life(code);
            if elapsed>=1.5*limit {return;}
            age=min(limit,elapsed/(1.-period*change.z));
            for(var i=0u;i<2u;i++){
                let at=inlet_shift(water.inlet,side,-age);
                age=clamp(age-(age-elapsed+period*(at.x-change.x))/(1.-period*at.z),0.,limit);
            }
        }
        if age>=spray_life(code) {return;}
        let hit=station+axis*surf.strike.y;
        let row=map_sample(hit);
        if !row.has_bed || row.body==NO_BODY {return;}
        let h=row.row.water.x+surf.strike.z;
        if h<=row.bed {return;}
        let forward=axis*surf.strike.w+row.row.water.yz;
        let strength=row.row.gains.x*surf.jet.x/length(vec2(surf.strike.w,surf.jet.x));
        foam_stocks.spray[slot]=SprayParcel(vec4(hit.x,h,hit.y,time-age),vec4(forward,strength,code));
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
