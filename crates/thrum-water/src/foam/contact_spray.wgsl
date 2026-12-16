// The existing parcel tail can present both crest spray and a bounded bank
// of contact events. No screen sample, camera or fixed step is read back.
@compute @workgroup_size(FAN_COUNT)
fn emit_contact_spray(@builtin(workgroup_id) group: vec3<u32>,
                       @builtin(local_invocation_index) lane: u32) {
    let source=group.x;
    let now=foam_settings.hold.y;
    var start=now;
    var point=vec2(0.0);
    var normal=vec2(0.0);
    var hull_velocity=vec2(0.0);
    var kick=0.0;
    var opacity=0.0;
    var slot=CONTACT_START+source*FAN_COUNT+lane;
    var seed=0.0;
    let hit=source>=HULL_LIMIT;
    var stern=false;
    if hit {
        let i=source-HULL_LIMIT;
        if i>=u32(foam_settings.hold.w) { return; }
        let strike=foam_settings.strikes[i];
        let stamp=foam_settings.release[i];
        start=stamp.x;
        slot=CONTACT_START+(HULL_LIMIT+u32(stamp.z))*FAN_COUNT+lane;
        seed=noise_hash(vec2(f32(lane)+stamp.y, floor(start*60.0)));
        let angle=(f32(lane)+seed)*6.2831853/f32(FAN_COUNT);
        normal=vec2(cos(angle),sin(angle));
        let r=max(0.02,strike.z);
        point=strike.xy;
        // Estimate a speed from a hemisphere of affected water. A small,
        // fast impact can have a tall jet but cannot cover a broad area.
        let u=strike.w/(1000.0*2.0943951*r*r*r);
        kick=min(8.0,u);
        opacity=smoothstep(0.26,1.9,u)*smoothstep(0.02,0.27,r);
        if opacity<=0.01 {return;}
    } else {
        if source>=foam_settings.banks.z {return;}
        let hull=foam_settings.hulls[source];
        if hull.extent_rate.z<=0.0 {return;}
        let old=foam_stocks.spray[slot];
        let age=now-old.origin_time.w;
        if old.drift_cover_seed.z>0.0 && age>=0.0 && age<spray_life(old.drift_cover_seed.w) {return;}
        seed=noise_hash(vec2(f32(source*FAN_COUNT+lane),floor(60.0*now)));
        // Sample both bow quarters. Sliding across the local normal in a
        // turn transfers flow to the loaded side automatically.
        let axis=hull.location_axis.zw;
        let side=select(-1.0,1.0,(lane&1u)!=0u)*vec2(-axis.y,axis.x);
        let half_size=hull.extent_rate.xy;
        let theta=0.135+0.87*seed;
        let n=vec2(cos(theta),sin(theta));
        hull_velocity=hull.velocity.xy;
        let origin=hull.location_axis.xy;
        stern=lane>=48u;
        point=origin+axis*(n.x*half_size.x)+side*(n.y*half_size.y);
        normal=normalize(axis*(n.x*half_size.y)+side*(n.y*half_size.x));
        if stern {
            point=origin-axis*half_size.x+side*(half_size.y*seed);
            normal=normalize(-axis+side*(0.24+seed));
        }
        let work=hull.extent_rate.z;
        opacity=smoothstep(12.0,920.0,work);
    }
    let row=map_sample(point);
    if row.body==NO_BODY {return;}
    let current=row.row.water.yz;
    let depth=select(1e30,row.row.water.x-row.bed,row.has_bed);
    let gains=limit_gains(row.row.gains,depth,water.heights,map.swash.x,map.origin_spacing_margin.w);
    let dt=foam_settings.camera.z;
    let wave=foam_column(point,gains,dt,current,map_wave_track(point,row.body,current));
    let wake=wake_at(point,dt);
    let level=row.row.water.x+wave.displacement.y+wake.x;
    if row.has_bed && level<=row.bed {return;}
    let flow=current+wave.velocity.xz;
    if hit {
        // A common origin and launch time keep all rim sectors joined.
        let i=source-HULL_LIMIT;
        let radius=foam_settings.strikes[i].z;
        let key=noise_hash(foam_settings.release[i].xy);
        let tag=192.0+key;
        let base=vec3(point.x,level-min(wake.x,0.0),point.y);
        foam_stocks.spray[slot]=SprayParcel(vec4(base,start),vec4(radius,kick,opacity,tag));
        return;
    }
    var drift=flow;
    if !hit {
        let relative=hull_velocity-flow;
        let normal_speed=select(max(0.0,dot(relative,normal)),0.52*length(relative),stern);
        let velocity=0.83*normal_speed+0.25*max(0.0,wave.velocity.y+wake.w);
        opacity*=smoothstep(0.72,3.8,normal_speed);
        let pick=noise_hash(vec2(seed,f32(lane)+now));
        if pick>opacity {return;}
        kick=min(7.5,velocity*(0.7+0.62*pick));
        drift=flow+normal*normal_speed*0.88+select(0.24,0.0,stern)*relative;
    }
    let code=128.0+clamp(round(kick*4.0),1.0,40.0)+seed;
    foam_stocks.spray[slot]=SprayParcel(vec4(point.x,level,point.y,start),vec4(drift,opacity,code));
}
