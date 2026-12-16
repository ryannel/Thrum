// Resolve the narrow free edge that can pass between the coarser
// whitecap samples. A rolling history on the section clock gives the
// same releases after a skipped presentation. Each lane owns one slot.
fn emit_rim(id:vec2<u32>){
    let slot=RIM_START+id.y*u32(FOAM_SIDE)+id.x;
    foam_stocks.spray[slot]=SprayParcel(vec4(0.0),vec4(0.0));

    let time=foam_settings.hold.y;
    let life=spray_life(256.0);
    let step=life/f32(RIM_SAMPLES);
    let salt=f32(id.y)*step;
    let born=floor((time-salt)/life)*life+salt;
    let axis=surf.transect.zw;
    let along=vec2(-axis.y,axis.x);
    let origin=surf.transect.xy;
    let cell=FOAM_SPACING[0];
    let camera=foam_settings.camera.xy;
    let lane=floor(dot(camera-origin,along)/cell)+f32(id.x)-0.5*f32(foam_settings.window.x);
    let seed=noise_hash(vec2(lane,round(born/step)));
    let station=origin+along*((lane+seed)*cell);
    var phase=0.0;
    for(var i=0u;i<foam_settings.banks.w;i++){
        let wave=surf_component(i);
        let raw=dot(wave.vector,station-camera)+wave.phase+wave.omega*(time-born);
        phase=incoming_pulse(wave,station,raw);
        if phase>=1.0 {break;}
    }
    if phase<1.0 {return;}
    let period=SURF_TAU/surf.carrier.w;
    let before=fract(surf.strike.x/period-(phase-1.0))*period;
    if before>period*0.5 {return;}

    let t=(phase-1.0)*surf.coarse.w;
    let at=vec2(i32(surf.reach.w)+2,i32(surf.jet.w)+i32(floor(t)));
    let a=textureLoad(breaker_section,at,0);
    let b=textureLoad(breaker_section,at+vec2(0,1),0);
    if min(a.z,b.z)<=0.0 {return;}
    let rim=mix(a,b,fract(t));
    let point=station+axis*rim.x;
    let answer=map_sample(point);
    if !answer.has_bed || answer.body==NO_BODY {return;}
    let h=answer.row.water.x+rim.y;
    let bottom=answer.bed;
    if h<=bottom {return;}
    // Shedding requires sufficient kinetic head at this wet site. Retain
    // the signed vertical component instead of turning a falling jet up.
    let strength=clamp(1.0-9.81*(h-bottom)/(rim.z*rim.z),0.0,1.0)*answer.row.gains.x;
    if strength<0.015 {return;}
    let v=axis*rim.z+answer.row.water.yz;
    let code=320.0+round(4.0*clamp(rim.w,-16.0,16.0))+seed;
    foam_stocks.spray[slot]=SprayParcel(vec4(point.x,h,point.y,born),vec4(v,strength,code));
}
