struct ShoreBirth {
    // Film and air before redistribution, share eligible to move, front-face weight.
    rates: vec4<f32>,
    // Direction to the receiving neighbour, local phase, folded-lip weight.
    face: vec4<f32>,
    body: u32,
    wet: u32,
    uprush: vec2<f32>,
}
@group(0) @binding(17) var<storage, read_write> shore_births: array<ShoreBirth>;

fn inlet_modes()->array<vec4<f32>,4> { return water.inlet; }
fn surf_component(index: u32) -> Component { return column_component(index); }

// reach.w is the last panel index, not the number of stations.
// After the final station, each motion row stores the vent, then
// the rim, then its material coordinate. Exit rows carry roof taps.
fn section_tail(row:i32) -> vec2<i32> {
    return vec2(i32(surf.reach.w)+1,i32(surf.jet.w)+row);
}
fn vent_moments(row:i32) -> vec4<f32> {
    return textureLoad(breaker_section,section_tail(row),0);
}

// Discharge from the collapsing pocket in metres of gas per second.
// Convolve its measured horizontal moments with the receiving cell.
// Both levels sample the same world location, even when the lip is
// metres ahead of its original material coordinate.
fn vent_rate(row:i32, s:f32, spacing:f32) -> vec2<f32> {
    let v=vent_moments(row);
    if v.x<=0.0 {return vec2(0.0);}
    let sigma=sqrt(v.z*v.z+spacing*spacing/12.0);
    let r=(s-v.y)/sigma;
    let rate=v.x*exp(-0.5*r*r)/(sqrt(SURF_TAU)*sigma);
    return vec2(rate,rate*v.w);
}

fn cavity_discharge(sample:SurfPoint,point:vec2<f32>,spacing:f32) -> vec2<f32>{
    if sample.incident_phase<1.0 || surf.jet.x<=0.0 || sample.transport.z<=0.0 {return vec2(0.0);}
    let period=SURF_TAU/surf.carrier.w;
    let phase=sample.incident_phase-1.0;
    let age=fract(phase-surf.strike.x/period)*period;
    if age>0.5*period {return vec2(0.0);}
    let t=fract(phase-0.5/surf.coarse.w)*surf.coarse.w;
    let j=i32(floor(t));
    let s=dot(point-surf.transect.xy,surf.transect.zw);
    let source=mix(vent_rate(j,s,spacing),vent_rate(j+1,s,spacing),fract(t));
    return vec2(sample.transport.z*source.x,source.y/max(source.x,0.00001));
}

// The horizontal carrier band packs two consecutive rows per texel.
fn section_carrier(point:vec2<f32>,sample:SurfPoint)->vec4<f32> {
    if sample.transport.z<=0.0 {return vec4(0.0);}
    let s=dot(point-surf.transect.xy,surf.transect.zw);
    let p=vec2(s/surf.reach.z,(sample.incident_phase-1.)*surf.coarse.w);
    var extra=vec2(0.0);
    var budget=vec2(0.0);
    if surf.jet.x>0.0 {
        let moments=bore_moments(p);
        budget=moments.xy;
        // The narrow toe is displaced relative to the material label.
        extra.x=roller_motion(point,moments).x-sample.agitation;
    }
    let i=vec2<i32>(floor(p));
    let offset=i32(surf.jet.w)+2*(i32(surf.coarse.w)+1);
    let t=vec2(i.x,offset+i.y/2);
    let a=mix(textureLoad(breaker_section,t,0),
         textureLoad(breaker_section,t+vec2(1,0),0),fract(p.x));
    if i.y%2==0 {return vec4(mix(a.xy,a.zw,fract(p.y))+extra,budget);}
    let b=mix(textureLoad(breaker_section,t+vec2(0,1),0).xy,
        textureLoad(breaker_section,t+vec2(1,1),0).xy,fract(p.x));
    return vec4(mix(a.zw,b,fract(p.y))+extra,budget);
}

fn shore_carrier(point:vec2<f32>, sample:SurfPoint)->vec4<f32> {
    if sample.runup.x<=0.0 {return section_carrier(point,sample);}
    // The shallow strip already uses horizontal columns. Its turnover
    // law loses k^(3/2) per plan area. Recover the equivalent k.
    let power=max(sample.runup.y,0.);
    let budget=swash_budget(power);
    if sample.runup.x>=1.0 {return vec4(0.0,sample.transport.x,budget);}
    let old=section_carrier(point,sample);
    return vec4(old.x*(1.-sample.runup.x),sample.transport.x,mix(old.zw,budget,sample.runup.x));
}

@compute @workgroup_size(8, 8)
fn prepare_shore_births(@builtin(global_invocation_id) id: vec3<u32>) {
    let level = id.z;
    let local = vec2<i32>(id.xy);
    if !foam_inside(local) { return; }
    if SHORE_SPRAY && surf.jet.x>0.0 && level==0u && id.y<RIM_SAMPLES+JET_SAMPLES {
        emit_rim(id.xy);
    }
    let spacing = FOAM_SPACING[level];
    let point = (vec2<f32>(foam_settings.origins[level].xy + local) + 0.5) * spacing;
    let answer = map_sample(point);
    var birth: ShoreBirth;
    birth.body = answer.body;
    if answer.has_bed && answer.body != NO_BODY {
        let depth = answer.row.water.x - answer.bed;
        let before = answer.row.gains * water.heights;
        let swash = min(map.swash.x * length(before), map.origin_spacing_margin.w);
        let cap = 0.6 * max(0.0, depth + swash);
        let floor_depth = max(depth, surf.controls.x);
        // For x tanh(x) = kd, x >= sqrt(kd) and tanh(x) >= x / sqrt(1 + x*x).
        // Dropping the group-velocity correction gives this shoaling ceiling.
        let kd = (SURF_TAU / 640.0) * floor_depth;
        let amplification = sqrt(sqrt(1.0 + 1.0 / kd));
        let long_crest = foam_settings.long_bounds.x * answer.row.gains.x * amplification;
        let can_break = 2.0 * long_crest > surf.controls.y * floor_depth;
        let can_lose_power = any(before.yzw > vec3(cap)) || before.x * amplification > cap;
        if (can_break || can_lose_power) && any(before > vec4(0.0)) {
            let gains = limit_gains(answer.row.gains, depth, water.heights, map.swash.x,
                map.origin_spacing_margin.w);
            let dt = foam_settings.camera.z;
            let stage = map.bodies[answer.body].level.y;
            let chop = foam_settings.camera.w;
            var sample = surf_forward(point, answer.body, answer.row, stage, foam_settings.camera.xy,
                dt, chop, water.heights, foam_settings.banks.w);
            let current = answer.row.water.yz;
            let track = map_wave_track(point, answer.body, current);
            let short = foam_column(point, vec4(0.0, gains.yzw * sample.short_weight), dt, current, track);
            let wake = wake_at(point, dt);
            let carrier=shore_carrier(point,sample);
            let thickness = depth + sample.displacement.y + short.displacement.y + wake.x
                + carrier.x * sample.transport.z;
            let wet = thickness > 0.0;
            birth.wet = select(1u, 2u, wet);
            if wet {
                if level == 0u && swash > 0.0 && depth < 0.27 * swash {
                    let bed_slope = swash_bed_slope(map_cell(point));
                    let surface_slope = short.slope + wake.yz + sample.swash_rates.xy
                        - sample.swash_rates.w * bed_slope;
                    let upward = short.velocity.y + wake.w + sample.swash_rates.z;
                    birth.uprush = swash_drift(surface_slope - bed_slope, upward, depth, swash);
                }
                let axis=surf.transect.zw;
                let drift=axis*carrier.y+vec2(-axis.y,axis.x)*sample.transport.w;
                birth.uprush = mix(birth.uprush, drift, sample.transport.z);
                let short_loss = lost_wave_power(vec4(0.0, answer.row.gains.yzw),
                    vec4(0.0, gains.yzw), water.heights);
                let roller=roller_release(carrier.zw)*sample.transport.z;
                sample.index+=roller.y-sample.jet.w;
                sample.jet.w=roller.y;
                let aeration = select(1.0, mix(0.018, 0.40, smoothstep(1.56, 2.36, sample.index)),
                    surf.coarse.w > 0.0);
                let distributed = 0.39 * (short_loss + sample.loss * aeration);
                // Phase increases shoreward. A falling face lies just ahead
                // of its crest; restrict neighbours to that same face.
                let direction = round(sample.direction * select(-1.0, 1.0, sample.phase < 0.55));
                let discharge=cavity_discharge(sample,point,spacing);
                // Optical stock densities, not additional liquid mass.
                // A column equivalent of 12 cm of escaping air renews
                // one e-fold of entrained stock. Foam renews more slowly.
                // Do not add a second source on top of a venting cavity.
                let air_flux=max(discharge.x,roller.x);
                let entrained=air_flux/AIR_COLUMN;
                // Air rising through the mixing depth in one turnover
                // reaches the film. Use the same bubble radius, 2.4 s
                // life and rise length as the entrainment budget.
                let rise_speed=0.637/2.4;
                let radius=0.00125;
                let projected=3.*roller.x/(4.*radius);
                let fraction=1.-exp(-rise_speed*inverseSqrt(max(1.e-6,carrier.z)));
                // Apply the same 60% surface survival as age_stocks.
                let surfaced=0.60*sample.runup.x*projected*fraction;
                birth.rates = vec4(distributed+0.38*entrained+surfaced, distributed * 0.22+entrained,
                    sample.loss * 0.39 * aeration * breaking_strength(sample), breaking_face(sample));
                birth.face = vec4(direction, sample.phase, sample.lip);
                if SHORE_SPRAY {
                    emit_shore_spray(level, local, point, sample, answer.row.water.x, current,discharge,carrier);
                }
            }
        }
    }
    shore_births[foam_index(0u, level, local)] = birth;
}

fn moved_shore_birth(source: ShoreBirth, destination: ShoreBirth) -> vec2<f32> {
    if source.body != destination.body || destination.wet != 2u { return vec2(0.0); }
    let difference = destination.face.z - source.face.z;
    if abs(difference) >= 0.85 { return vec2(0.0); }
    let face = destination.rates.w - source.rates.w;
    let lip = destination.rates.w * destination.face.w - source.rates.w * source.face.w;
    return source.rates.z * vec2(0.65, 0.20) * clamp(2.0 * vec2(face, lip), vec2(0.0), vec2(1.0));
}

fn shore_rates(level: u32, local: vec2<i32>, distributed: f32) -> vec2<f32> {
    let source = shore_births[foam_index(0u, level, local)];
    if source.wet == 0u { return vec2(distributed, 0.22 * distributed); }
    if source.wet != 2u { return vec2(0.0); }
    var rates = source.rates.xy;
    let forward = local + vec2<i32>(source.face.xy);
    if source.rates.z > 0.0 && foam_inside(forward) {
        let moved = moved_shore_birth(source, shore_births[foam_index(0u, level, forward)]);
        rates.x -= moved.x + moved.y;
    }
    if source.rates.w > 0.0 {
        for (var z = -1; z <= 1; z++) {
            for (var x = -1; x <= 1; x++) {
                let offset = vec2(x, z);
                let neighbour = local + offset;
                if all(offset == vec2(0)) || !foam_inside(neighbour) { continue; }
                let other = shore_births[foam_index(0u, level, neighbour)];
                if all(vec2<i32>(other.face.xy) == -offset) {
                    rates += moved_shore_birth(other, source);
                }
            }
        }
    }
    return rates;
}

fn shore_state(level:u32,local:vec2<i32>)->u32 {
    return shore_births[foam_index(0u,level,local)].wet;
}

fn stranded_shore(local: vec2<i32>) -> bool {
    return shore_births[foam_index(0u, 0u, local)].wet == 1u;
}

fn shore_uprush(level: u32, local: vec2<i32>, plain: vec2<f32>) -> vec2<f32> {
    let sample = shore_births[foam_index(0u, level, local)];
    return select(sample.uprush, plain, sample.wet == 0u);
}
