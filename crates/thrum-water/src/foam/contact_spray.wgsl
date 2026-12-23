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
    var sheet=false;
    var bow_fan=false;
    // Launch speed of this station's last sheet and the seconds since.
    var before=vec2(0.0,foam_settings.time_wind.x);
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
        let old=foam_stocks.spray[slot];
        if hull.extent_rate.z<=0.0 {
            // Clear of the water. The next sheet starts from nothing.
            if old.drift_cover_seed.w>=BOW_CODE {
                foam_stocks.spray[slot]=SprayParcel(vec4(0.),vec4(0.));
            }
            return;
        }
        let age=now-old.origin_time.w;
        sheet = lane < 2u * BOW_STATIONS && hull_driven(hull);
        if sheet || old.drift_cover_seed.w >= BOW_CODE {
            // A dry or missing neighbour must break the sheet this step.
            let station = BOW_CODE + f32(source * FAN_COUNT + lane);
            if old.drift_cover_seed.w == station && age >= 0. && age <= BOW_MEMORY {
                before = vec2(old.drift_cover_seed.z, age);
            }
            foam_stocks.spray[slot] = SprayParcel(vec4(0.), vec4(0.));
        } else if old.drift_cover_seed.z>0.0 && age>=0.0 && age<spray_life(old.drift_cover_seed.w) {return;}
        seed=noise_hash(vec2(f32(source*FAN_COUNT+lane),floor(60.0*now)));
        // Sample both bow quarters. Sliding across the local normal in a
        // turn transfers flow to the loaded side automatically.
        let axis=hull.location_axis.zw;
        let side=select(-1.0,1.0,(lane&1u)!=0u)*vec2(-axis.y,axis.x);
        let half_size=hull.extent_rate.xy;
        stern=lane>=48u;
        bow_fan = !sheet && !stern && hull_driven(hull);
        var theta=0.135+0.87*seed;
        if bow_fan {
            // One free parcel per sector on each quarter. Its departure
            // still varies within the sector, even on a steady course.
            let sector = lane / 2u - BOW_STATIONS;
            theta = 0.07 + 0.91 * (f32(sector) + seed) / 8.;
        }
        let n=vec2(cos(theta),sin(theta));
        let origin=hull.location_axis.xy;
        point=origin+axis*(n.x*half_size.x)+side*(n.y*half_size.y);
        normal=normalize(axis*(n.x*half_size.y)+side*(n.y*half_size.x));
        if sheet {
            let bow = bow_section(hull, lane);
            point = bow.point;
            normal = bow.normal;
            hull_velocity = bow.velocity;
        } else {
            if stern {
                let half_stern = select(half_size.y, hull.section.x, hull.section.x >= 0.);
                point=origin-axis*half_size.x+side*(half_stern*seed);
                normal=normalize(-axis+side*(0.24+seed));
            } else if bow_fan || hull.section.x >= 0. {
                let shape = hull_section(hull, n.x);
                point = origin + axis*(n.x*half_size.x) + side*shape.x;
                normal = normalize(axis*shape.y + side);
            }
            hull_velocity = contact_velocity(hull, point - origin);
        }
        let work=hull.extent_rate.z;
        opacity=smoothstep(12.0,920.0,work);
    }
    let row=map_sample(point);
    if row.body==NO_BODY {return;}
    let current=row.row.water.yz;
    let depth=select(1e30,row.row.water.x-row.bed,row.has_bed);
    let gains=limit_gains(row.row.gains,depth,water.heights,map.swash.x,map.origin_spacing_margin.w);
    let dt=select(foam_settings.camera.z, 0.0, sheet);
    let wave=foam_column(point,gains,dt,current,map_wave_track(point,row.body,current));
    let wake=wake_at(point,dt);
    let level=row.row.water.x+wave.displacement.y+wake.x;
    if row.has_bed && level<=row.bed {return;}
    let flow=current+wave.velocity.xz+wake_velocity(point,dt);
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
    if sheet || bow_fan {
        // Keep tangential through-flow in the moving frame. Only the
        // inward normal component can be redirected out and up. Scale
        // it down when the reported dissipation cannot process a stream
        // one beam wide and one hub depth deep at the approach speed.
        // A hub in the air leaves the thin stream that the bow still meets.
        let hull = foam_settings.hulls[source];
        let relative = hull_velocity - flow;
        let incoming = max(0., dot(relative, normal));
        let power = 1000. * hull.extent_rate.y * max(BOW_STREAM, hull.extent_rate.w) * pow(length(relative), 3.);
        let load = sqrt(min(1., hull.extent_rate.z / max(0.1, power)));
        let head = load * incoming;
        let tangent = incoming * normal - relative;
        var across: f32;
        if sheet {
            // Two ripples travel down the hull on gravity time at the
            // beam scale. Adjacent stations see the same wave pass.
            let phase = now * sqrt(9.81 / hull.extent_rate.y);
            let side_phase = select(0., 1.65, (lane & 1u) != 0u);
            let along = f32(lane / 2u) * hull.extent_rate.x / f32(BOW_STATIONS - 1u);
            let ripple = along / hull.extent_rate.y;
            across = 0.21 + 0.11 * sin(2.2 * phase - 4.1 * ripple + side_phase)
                + 0.07 * sin(5.5 * phase - 7.4 * ripple - side_phase);
        } else {
            across = 0.44 + 0.41 * noise_hash(vec2(seed, f32(lane) + now));
        }
        let run = tangent + normal * (head * across);
        let lift = head * sqrt(1. - across * across);
        // Only the intercepted stream feeds this sheet. Retain the
        // resolved vertical speed up to that stream's lift. A rising
        // crest supplies kinetic head, a falling one opposes the rise.
        // Adding the two speeds would manufacture the cross term.
        let carried = clamp(wave.velocity.y + wake.w, -lift, lift);
        let rise = sqrt(max(0., lift * lift + carried * abs(carried)));
        if bow_fan {
            // The fan leaves the moving frame. Round down the stored
            // vertical speed so encoding cannot add kinetic energy.
            opacity *= smoothstep(0.72, 3.15, head);
            let bin = floor(4. * min(10., rise));
            if bin < 1. || opacity < 0.01 {return;}
            foam_stocks.spray[slot] = SprayParcel(vec4(point.x, level, point.y, start),
                vec4(hull_velocity + run, opacity, BOW_FAN + bin + seed));
            return;
        }
        // Thrown water climbs and falls under gravity, so the crown of
        // the sheet cannot follow a slam or a lost supply at once.
        let reach = 9.81 * before.y;
        let crown = clamp(rise, max(0., before.x - reach), before.x + reach);
        let id = f32(source * FAN_COUNT + lane);
        foam_stocks.spray[slot] = SprayParcel(vec4(point.x, level, point.y, start),
            vec4(run, crown, BOW_CODE + id));
        return;
    }
    var drift=flow;
    if !hit {
        let relative=hull_velocity-flow;
        let hull = foam_settings.hulls[source];
        let surveyed = stern && hull.section.x > 0.;
        let u = dot(relative, hull.location_axis.zw);
        let head = transom_speed(u, wake.x);
        let encounter = select(max(0.0,dot(relative,normal)),0.52*length(relative),stern);
        let normal_speed = select(encounter, head, surveyed);
        let velocity=0.83*normal_speed+0.25*max(0.0,wave.velocity.y+wake.w);
        opacity*=smoothstep(0.72,3.8,normal_speed);
        let pick=noise_hash(vec2(seed,f32(lane)+now));
        if pick>opacity {return;}
        if surveyed {
            // Spend the returning parcel's kinetic head once, split
            // between an outward fan and lift in the hull frame.
            let spread = 0.5 * seed;
            // The parcel stores quarter metres per second. Round
            // downward so encoding cannot add kinetic energy.
            kick = 0.25 * floor(4. * head * sqrt(1. - spread * spread));
            drift = hull_velocity + normal * (head * spread);
        } else {
            kick=min(7.5,velocity*(0.7+0.62*pick));
            drift=flow+normal*normal_speed*0.88+select(0.24,0.0,stern)*relative;
        }
    }
    let code=128.0+clamp(round(kick*4.0),1.0,40.0)+seed;
    foam_stocks.spray[slot]=SprayParcel(vec4(point.x,level,point.y,start),vec4(drift,opacity,code));
}
