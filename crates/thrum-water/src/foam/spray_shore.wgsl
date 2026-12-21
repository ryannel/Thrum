// Gas is released in world columns. Use the first wet interface above
// those columns, including where the jet has folded back on itself.
// Only a parcel that is actually about to launch reads this stencil.
fn vent_roof_tap(j:i32,i:i32)->vec2<f32>{
    let at=section_tail(j)+vec2(i/2,i32(surf.coarse.w)+1);
    let q=textureLoad(breaker_section,at,0);
    return select(q.xy,q.zw,(i&1)!=0);
}

fn vent_roof(j:i32, s:f32, spacing:f32)->vec3<f32>{
    let v=vent_moments(j);
    if v.x<=0.0 {return vec3(0.0);}
    let u=clamp(3.0+(s-v.y)/v.z,0.0,6.0);
    let i=i32(floor(u));
    let roof=mix(vent_roof_tap(j,i),vent_roof_tap(j,i+1),fract(u));
    let rate=vent_rate(j,s,spacing).x;
    return vec3(roof*rate,rate);
}

// The shore solver supplies forward speed, vertical speed, and the
// fraction of dynamic head above the local long-wave speed. Contact also
// supplies the relative speed normal to the lower branch. These are spray
// sources only. Neither threshold modifies the free surface or its timing.
fn emit_shore_spray(level: u32, local: vec2<i32>, point: vec2<f32>,
    sample: SurfPoint, level_m: f32, current: vec2<f32>, discharge:vec2<f32>,carrier:vec4<f32>) {
    let cell = foam_settings.origins[level].xy + local;
    // One writer in each four-by-four stratum, stable in world space.
    // Always choosing its first column imprints a lattice on the crest.
    let bits=bitcast<vec2<u32>>(cell);
    let block=bits >> vec2(2u);
    let sample_id=u32(noise_hash(vec2<f32>(cell >> vec2(2u))) * 16.0);
    if any((bits & vec2(3u)) != (vec2(sample_id,sample_id>>2u)&vec2(3u))) {return;}
    let distance = abs(point - foam_settings.camera.xy);
    let far = smoothstep(25.0, 31.0, max(distance.x, distance.y));
    let coverage = select(1.0 - far, far, level == 1u);
    // The overturning edge already has its own release positions.
    // Avoid a second source of spray sampled on the foam grid.
    let crown = select(sample.jet.z,0.0,surf.jet.x>0.0);
    let vent=1.0-exp(-discharge.x/max(0.1,discharge.y));
    let through_air=vent>sample.jet.w;
    let strike = max(sample.jet.w,vent);
    let breaking = strike>crown;
    let density = coverage * sample.section_weight * max(crown, strike);
    if density < 0.045 { return; }
    let width = u32(FOAM_SIDE) / 4u;
    let key = block & vec2(width - 1u);
    let slot = (level * width + key.y) * width + key.x;
    // Integrate continuous release over accepted ticks. A variable
    // presentation fraction must not skip or repeat part of a step.
    let roller = breaking && !through_air;
    let time = foam_settings.hold.y + select(0., bitcast<f32>(foam_settings.window.w), roller);
    let old = foam_stocks.spray[slot];
    let age = time - old.origin_time.w;
    let relieved = breaking && old.drift_cover_seed.w>=64.0;
    if !relieved && age >= 0.0 && old.drift_cover_seed.z > 0.0 && age < spray_life(old.drift_cover_seed.w) &&
        length(old.origin_time.xz - point) < 22.0 { return; }
    var seed: f32;
    var born = time;
    if roller {
        // Stagger the sustained discharge on the world grid. Each
        // column keeps its own release time as the view moves.
        seed = noise_hash(vec2<f32>(cell) + vec2(23.7, 0.85));
        let life = spray_life(4. + seed);
        let phase = noise_hash(vec2<f32>(cell.yx) - vec2(7.43, 61.2));
        let lag = fract(time / life + phase) * life;
        if lag >= foam_settings.time_wind.x { return; }
        born -= lag;
    } else {
        seed = noise_hash(vec2<f32>(cell) + floor(31.0 * time) * vec2(0.149, 0.392));
    }
    let spray_point = point + select(sample.displacement.xz,vec2(0.0),breaking);
    var outlet=vec2(sample.displacement.y,sample.jet.x);
    if breaking {
        outlet=vec2(sample.displacement.y+carrier.x*sample.transport.z,carrier.y);
    }
    if through_air && breaking {
        let s=dot(point-surf.transect.xy,surf.transect.zw);
        let t=fract(sample.incident_phase-1.0-0.5/surf.coarse.w)*surf.coarse.w;
        let j=i32(floor(t));
        let a=vent_roof(j,s,FOAM_SPACING[level]);
        let b=vent_roof(j+1,s,FOAM_SPACING[level]);
        let r=mix(a,b,fract(t));
        outlet=r.xy/max(1e-6,r.z);
    }
    let origin = vec3(spray_point.x, level_m + outlet.x, spray_point.y);
    // Partition a parcel's speed between a side fan, lift and travel.
    // The fractional part selects the child directions in the draw. Keep
    // both vertical speed and the source class in the integer part.
    let impact_speed=select(sqrt(2.0*carrier.z),discharge.y,through_air);
    let kick=select(max(0.0,sample.jet.x)*sqrt(crown),impact_speed,breaking);
    let lift=select(max(0.0,sample.jet.y+0.5*kick),kick,breaking);
    let forward=select(sqrt(max(0.0,sample.jet.x*sample.jet.x-0.25*kick*kick)),
        outlet.y,breaking);
    let velocity=current + sample.direction * forward;
    let kind=select(64.0,4.0,breaking)+round(4.0*clamp(lift,0.0,14.5));
    foam_stocks.spray[slot] = SprayParcel(vec4(origin, born), vec4(velocity, density, kind + seed));
}
