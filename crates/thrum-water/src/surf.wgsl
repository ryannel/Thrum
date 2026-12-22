fn surf_shoaling(k0: f32, depth: f32) -> f32 {
    let kd = k0 * depth;
    if kd >= 20.0 { return 1.0; }
    var x = max(kd, sqrt(kd));
    for (var i = 0u; i < 6u; i++) {
        let t = tanh(x);
        x -= (x * t - kd) / (t + x * (1.0 - t * t));
    }
    let r = 2.0 * x;
    return sqrt(1.0 / (tanh(x) * (1.0 + r / sinh(r))));
}

fn section_row(row: i32, phase: f32) -> vec3<f32> {
    let size = i32(surf.jet.z);
    let sample = fract(phase / SURF_TAU) * f32(size);
    let i = i32(floor(sample)) % size;
    let a = textureLoad(breaker_section, vec2(i, row), 0).xy;
    let b = textureLoad(breaker_section, vec2((i + 1) % size, row), 0).xy;
    return vec3(mix(a, b, fract(sample)), (b.y - a.y) * f32(size) / SURF_TAU);
}

fn surf_section(phase: f32, index: f32) -> vec3<f32> {
    let end = i32(surf.jet.w) - 1;
    var lo = 0;
    var hi = end;
    while hi - lo > 1 {
        let i = (lo + hi) / 2;
        if index < textureLoad(breaker_section, vec2(0, i), 0).z {
            hi = i;
        } else {
            lo = i;
        }
    }
    let a = textureLoad(breaker_section, vec2(0, lo), 0).z;
    let b = textureLoad(breaker_section, vec2(0, hi), 0).z;
    return mix(section_row(lo, phase), section_row(hi, phase), clamp((index - a) / (b - a), 0.0, 1.0));
}

fn contour_plane(cell: Cell, stage: u32) -> vec3<f32> {
    let layer = i32(surf.bounds.w) + i32(stage);
    var result = vec3(0.0);
    for (var i = 0u; i < 4u; i++) {
        result += cell.weights[i] * textureLoad(surf_exposures, cell.corners[i], layer, 0).xyz;
    }
    return result;
}

fn shore_contour(cell: Cell, stages: StageBlend) -> vec3<f32> {
    let low = contour_plane(cell, stages.low);
    if stages.weight == 0.0 { return low; }
    return mix(low, contour_plane(cell, stages.high), stages.weight);
}

fn contour_short_weight(depth: f32, swash: f32, coverage: f32, thickness: f32) -> f32 {
    // Short geometry needs clearance in the outer overlap as well as the
    // inner profile. Leave shading normals to the pixel path.
    let depth_weight = smoothstep(0.85, 1.3, depth / swash);
    let clearance = smoothstep(0.12, 0.4, thickness / swash);
    return mix(1.0, depth_weight * clearance, smoothstep(0.0, 1.0, coverage));
}

struct SurfMoments {
    field: vec2<f32>,
    rate: vec2<f32>,
    re_vector: vec2<f32>,
    im_vector: vec2<f32>,
    horizontal: vec2<f32>,
    variance: f32,
    pulse: f32,
}

fn surf_moments_lanes(point: vec2<f32>, cell: Cell, column: SurfColumn,
    floor_depth: f32, fade: f32, gain: f32, anchor: vec2<f32>, dt: f32, chop: f32,
    count: u32, local: bool, first: u32, stride: u32) -> SurfMoments {
    var result: SurfMoments;
    for (var i = first; i < count; i += stride) {
        let wave = surf_component(i);
        if wave.amplitude == 0.0 { continue; }
        let k0 = 1.0 / wave.inverse_k;
        let wavelength = SURF_TAU * wave.inverse_k;
        var amplitude = wave.amplitude * gain;
        var lag = 0.0;
        var vector = wave.vector;
        if cell.inside && wavelength >= 20.0 && wavelength <= 640.0 {
            var shore = ShoreSample(0.0, vec2(0.0), 1.0, true);
            if column.joined {
                shore = surf_join_sample(column.join, cell, point, wave.shore_sector, wavelength, local);
            } else if column.transformed {
                shore = shore_sample(cell, point, column.stages, wave.shore_sector, wavelength, local);
            }
            amplitude *= sqrt(max(0.0, shore.exposure));
            if shore.valid {
                lag = k0 * shore.lag;
                if local {
                    amplitude *= mix(1.0, wave_shoaling(k0, floor_depth), fade);
                    vector += k0 * shore.gradient * column.survey;
                }
            }
        }
        let raw_phase = dot(wave.vector, point - anchor) + wave.phase - wave.omega * dt;
        if surf.coarse.w > 0.0 && local {
            result.pulse += incoming_pulse(wave,point,raw_phase);
        }
        let phase = raw_phase + lag;
        let moment = amplitude * vec2(cos(phase), sin(phase));
        result.field += moment;
        result.rate += vec2(moment.y, -moment.x) * wave.omega;
        result.variance += 0.5 * amplitude * amplitude;
        if local {
            result.re_vector += moment.x * vector;
            result.im_vector += moment.y * vector;
            result.horizontal -= chop * moment.y * vector / max(length(vector), 1.0e-20);
        }
    }
    return result;
}

// The still-water contour keeps the approaching phase with no shoaling.
fn contour_phase(sample: SurfMoments, swash: f32) -> vec2<f32> {
    let field = sample.field;
    let rate = sample.rate;
    let variance = sample.variance;
    let envelope = length(field);
    if envelope == 0.0 { return vec2(0.0); }
    let scale = min(1.0, 0.6 * swash / (4.0 * sqrt(variance)));
    let u = clamp(scale * envelope / (SWASH_C * swash), 0.0, 1.0);
    let weight = u * u * (3.0 - 2.0 * u);
    let envelope_rate = dot(field, rate) / envelope;
    let q = field.x / envelope;
    let weight_rate = 6.0 * u * (1.0 - u) * scale * envelope_rate / (SWASH_C * swash);
    return vec2(q * weight, q * weight_rate + weight * (rate.x - q * envelope_rate) / envelope);
}

fn swash_wet_floor(thickness: f32, swash: f32) -> f32 {
    let floor = 0.08 * swash;
    let knee = 0.15 * swash;
    let t = clamp((thickness - floor) / knee, 0.0, 1.0);
    return select(floor + knee * t * t * (2.0 - t), thickness, t == 1.0);
}

struct SurfPoint {
    displacement: vec3<f32>,
    index: f32,
    phase: f32,
    loss: f32,
    variance: f32,
    direction: vec2<f32>,
    section_weight: f32,
    lip: f32,
    short_weight: f32,
    swash_rates: vec4<f32>, // slope xz, upward velocity, height change per metre of depth
    section_throw: vec2<f32>,
    phase_step: f32,
    jet: vec4<f32>,
    transport: vec4<f32>, // normal to shore, up, weight, along shore
    runup: vec3<f32>, // share of transport, turnover power, material offset
    incident_phase: f32,
    agitation:f32,
}

// Match the incident component before any bathymetry-dependent phase lag.
// The pressure solution already contains the travel across the measured
// reach. Using the shoaled phase again would refract a second time.
fn incoming_pulse(wave: Component, point: vec2<f32>, raw_phase: f32) -> f32 {
    let mismatch = wave.vector - surf.carrier.xy;
    if surf.coarse.w == 0.0 || dot(mismatch,mismatch) >= 1e-12 ||
         abs(wave.amplitude-surf.carrier.z) >= 0.00001 {return 0.0;}
    let s = dot(point-surf.transect.xy,surf.transect.zw);
    let at_entry = raw_phase + (surf.reach.y-s)*dot(wave.vector,surf.transect.zw);
    let side = dot(point-surf.transect.xy,vec2(-surf.transect.w,surf.transect.z));
    return 1.0 + fract(-at_entry / SURF_TAU - inlet_delay(side));
}

struct Pulse {
    field: vec4<f32>,
    fold: f32,
    shed: f32,
    weight: f32,
    hit:f32,
    agitation:f32,
}

// Same exposed crest as section/plunge/agitation.rs. Only the free
// sheet above both the datum and the strike can carry these ripples.
fn crest_ripple(point:vec2<f32>, phase:f32, flow:vec4<f32>)->vec2<f32> {
    let clear=flow.y-max(0.,surf.strike.z);
    if SURF_RUNUP_ENABLED || clear<=0.0 || flow.z<=0.0 {return vec2(0.0);}
    let axis=surf.transect.zw;
    let l=dot(point-surf.transect.xy,vec2(-axis.y,axis.x));
    let harmonic=vec4(8.,13.,17.,21.);
    let omega=harmonic*surf.carrier.w;
    let k=vec4(1.,-1.,1.,-1.)*omega*omega/9.81;
    let inv=vec4(1.)/omega;
    let angle=k*l+SURF_TAU*(vec4(0.,0.25,0.5,0.75)-harmonic*phase);
    let spread=sqrt(1.225/(2.*1000.))*flow.z;
    let cap=min(1.0/dot(inv,abs(k)),0.125*surf.carrier.z/dot(inv,vec4(1.)));
    let speed=smoothstep(0.,surf.carrier.z,clear)*min(spread,cap);
    return speed*vec2(dot(cos(angle),inv),dot(sin(angle),vec4(1.0)));
}

fn pulse_at(point:vec2<f32>, phase: f32, depth: f32) -> Pulse {
    let s=dot(point-surf.transect.xy,surf.transect.zw);
    let span = surf.reach.z * surf.reach.w;
    let guard = 9.81 / (surf.carrier.w * surf.carrier.w);
    let window = smoothstep(0.0, guard, s-surf.reach.y) * smoothstep(0.0, 0.5*guard, span-s);
    var result: Pulse;
    if window == 0.0 {return result;}
    let uv = vec2(s/surf.reach.z,phase*surf.coarse.w);
    let a = vec2<i32>(floor(uv)) + vec2(0,i32(surf.jet.w));
    let f = fract(uv);
    let left = mix(textureLoad(breaker_section,a,0), textureLoad(breaker_section,a+vec2(0,1),0), f.y);
    let right = mix(textureLoad(breaker_section,a+vec2(1,0),0),textureLoad(breaker_section,a+vec2(1,1),0),f.y);
    let field = mix(left,right,f.x);
    let stretch = 1.0 + (right.x-left.x)/surf.reach.z;
    result.field = field;
    if surf.jet.x>0.0 {
        let ripple=crest_ripple(point,phase,field);
        result.field.y+=ripple.x;
        result.field.w+=ripple.y;
        let moments=bore_moments(vec2((s+field.x)/surf.reach.z,uv.y));
        let v=roller_motion(point,moments);
        result.field.y+=v.x;
        result.field.w+=v.y;
        result.agitation=v.x;
        result.hit=roller_release(moments.xy).y;
    }
    result.weight = window;
    let airborne = smoothstep(0.0, surf.carrier.z, field.y);
    // A free crest can throw water before its leading edge has turned.
    // Use excess kinetic head on the exposed, descending side for spray.
    // A reversed tangent belongs to the inside of the breaking sheet.
    let kinetic=field.z*max(0.0,field.z);
    let excess=max(0.0,1.0-9.81*max(0.0,depth+field.y)/max(1e-6,kinetic));
    let falling=smoothstep(0.0,0.5,(left.y-right.y)/surf.reach.z);
    let outside = smoothstep(0.0,0.25,stretch);
    result.fold = window * (1.0 - smoothstep(-0.15, 0.42, stretch)) * airborne;
    result.shed = window * excess * falling * outside * airborne;
    return result;
}

// Energy and velocity are stored on fixed horizontal columns, not
// material panels. The lower surface and the lip have different speeds.
fn bore_moments(p: vec2<f32>) -> vec4<f32> {
    if p.x<0.0 || p.x>=surf.reach.w {return vec4(0.0);}
    let n=i32(surf.coarse.w)+1;
    let offset=i32(surf.jet.w)+2*n+(n+1)/2;
    let at=vec2<i32>(floor(p))+vec2(0,offset);
    let a=mix(textureLoad(breaker_section,at,0),
         textureLoad(breaker_section,at+vec2(1,0),0),fract(p.x));
    let b=mix(textureLoad(breaker_section,at+vec2(0,1),0),
         textureLoad(breaker_section,at+vec2(1,1),0),fract(p.x));
    return mix(a,b,fract(p.y));
}

// Optical source only. Use the low end of the measured entrainment
// plus splash fraction. Charge for submerging air through one rise
// length AND ejecting an equal liquid volume at the turbulent speed.
// Return air flux per plan area and ballistic spray coverage.
fn swash_budget(power:f32)->vec2<f32> {
    return vec2(pow(max(power,0.),2.0/3.0),power);
}

fn roller_release(budget:vec2<f32>) -> vec2<f32> {
    let flux=0.065*budget.y/(9.81*0.637+budget.x);
    let flight=2.0*sqrt((2.0/3.0)*budget.x)/9.81;
    let projected=3.0*flux*flight/(4.0*0.00125);
    return vec2(flux,1.0-exp(-projected));
}

// Same transverse harmonics, pressure and vertical variance as
// thrum-water-model section/plunge/agitation.rs. Use the first
// moments of the moving stock for the release coordinate and age.
fn roller_motion(point:vec2<f32>, q:vec4<f32>)->vec2<f32>{
    if q.x<=1e-5 {return vec2(0.0);}
    let l=dot(point-surf.transect.xy,vec2(-surf.transect.w,surf.transect.z));
    let scale=SURF_TAU/(8.0*surf.carrier.z);
    let a=vec4(3.0,-4.0,6.0,-9.0);
    let b=vec4(4.0,7.0,11.0,17.0);
    let w=sqrt(9.81*scale*sqrt(a*a+b*b));
    let angle=scale*(a*(q.z/q.x)+b*l)-w*(q.w/q.x);
    let inv=vec4(1.0)/w;
    let variance=0.5*dot(inv,inv);
    let speed=min(2.0*q.x/(3.0*9.81*sqrt(variance)),sqrt(q.x/3.0));
    return speed*vec2(dot(cos(angle),inv),dot(sin(angle),vec4(1.0)));
}

fn plunging_lip(sample: SurfPoint) -> f32 {
    return max(0.48 * sample.jet.z, sample.jet.w);
}

fn breaking_strength(sample: SurfPoint) -> f32 {
    return sample.section_weight * smoothstep(1.0, 1.35, sample.index);
}

fn breaking_face(sample: SurfPoint) -> f32 {
    if surf.coarse.w>0.0 {return plunging_lip(sample);}
    return breaking_strength(sample) * smoothstep(-0.10, 0.30, sample.phase) *
        (1.0 - smoothstep(0.55, 0.90, sample.phase));
}

struct SurfColumn {
    valid: bool,
    depth: f32,
    floor_depth: f32,
    swash: f32,
    fade: f32,
    ratio: f32,
    contour: vec3<f32>,
    support: f32,
    inner: f32,
    survey: f32,
    cell: Cell,
    stages: StageBlend,
    transformed: bool,
    joined: bool,
    join: SurfJoin,
    empty: SurfPoint,
}

fn surf_column(point: vec2<f32>, body: u32, row: MapRow, stage: f32,
    heights: vec4<f32>, count: u32) -> SurfColumn {
    return surf_column_at(point, body, row, stage, heights, count, false);
}

fn surf_column_at(point: vec2<f32>, body: u32, row: MapRow, stage: f32,
    heights: vec4<f32>, count: u32, previous: bool) -> SurfColumn {
    var column: SurfColumn;
    var empty: SurfPoint;
    empty.short_weight = 1.0;
    if row.gains.x == 0.0 || heights.x == 0.0 || count == 0u {
        column.empty = empty;
        return column;
    }
    let cell = map_cell(point);
    let depth = select(1.0e30, row.water.x - cell.bed, cell.inside);
    let floor_depth = max(depth, surf.controls.x);
    let swash = min(map.swash.x * length(heights * row.gains), map.origin_spacing_margin.w);
    if depth + swash <= 0.0 {
        // With no remaining height and the section faded out, the input
        // variance is the plain layer's. Keep it for interpolation at the
        // wet edge, where the bed cuts the distant foam estimate.
        let rms = heights.x * row.gains.x * 0.25;
        empty.variance = rms * rms;
        column.empty = empty;
        return column;
    }
    let draw = SWASH_C * swash / (1.0 - SWASH_C);
    var fade = f32(depth > 0.0);
    if swash > 0.0 { fade = smoothstep(draw, 0.5 * swash, depth); }
    var record = surf.bodies[body];
    var stages: StageBlend;
    var join: SurfJoin;
    var joined = SURF_JOIN_ENABLED && cell.inside && map.bodies[body].layers.x == 2u;
    var direct_stage = stage;
    if joined {
        join = surf_join(point, cell, body, previous);
        for (var id = 0u; id < map.size_count_sea.z; id++) {
            if join.weights[id] == 1.0 {
                record = surf.bodies[id];
                direct_stage = surf_body_at(id, previous).level.y;
                joined = false;
                break;
            }
        }
    }
    let transformed = cell.inside && record.count > 0u;
    if transformed { stages = surf_stages(record, direct_stage); }
    let ratio = depth / max(swash, 1e-20);
    var contour = vec3(0.0);
    if swash > 0.0 && depth < 4.0 * map.origin_spacing_margin.w {
        if joined {
            for (var id = 0u; id < map.size_count_sea.z; id++) {
                let weight = join.weights[id];
                let receiver = surf.bodies[id];
                if weight > 0.0 && receiver.count > 0u {
                    let receiver_stage = surf_stages(receiver, surf_body_at(id, previous).level.y);
                    contour += weight * shore_contour(cell, receiver_stage);
                }
            }
        } else if transformed {
            contour = shore_contour(cell, stages);
        }
    }
    let support = smoothstep(0.0, 1.0, contour.z);
    let inner = support * (1.0 - smoothstep(0.35, 0.85, ratio));
    // The sea enters through the same relaxation band as the lag and
    // exposure solve. The pressure transect carries no information about
    // the bed outside that survey, even along a very long crest.
    var survey = 1.0;
    if surf.coarse.w > 0.0 && body == map.size_count_sea.w {
        let grid = (point-map.origin_spacing_margin.xy)/map.origin_spacing_margin.z;
        let size = vec2<f32>(map.size_count_sea.xy);
        let edge = min(grid,size-1.0-grid);
        survey = smoothstep(0.0,min(size.x,size.y)*0.125,min(edge.x,edge.y));
    }
    return SurfColumn(true, depth, floor_depth, swash, fade*survey, ratio, contour, support, inner, survey,
        cell, stages, transformed, joined, join, empty);
}

fn surf_column_moments(column: SurfColumn, point: vec2<f32>, row: MapRow, anchor: vec2<f32>,
    dt: f32, chop: f32, count: u32, local: bool, first: u32, stride: u32) -> SurfMoments {
    var position = point;
    var at = column.cell;
    if !local {
        position += column.contour.xy / column.contour.z;
        at = map_cell(position);
    }
    return surf_moments_lanes(position, at, column,
        column.floor_depth, column.fade, row.gains.x, anchor, dt, chop, count, local, first, stride);
}

fn surf_forward(
    point: vec2<f32>, body: u32, row: MapRow, stage: f32, anchor: vec2<f32>,
    dt: f32, chop: f32, heights: vec4<f32>, count: u32) -> SurfPoint {
    let column = surf_column(point, body, row, stage, heights, count);
    if !column.valid { return column.empty; }
    let ordinary = surf_column_moments(column, point, row, anchor, dt, chop, count, true, 0u, 1u);
    var swash_moments: SurfMoments;
    if column.inner > 0.0 {
        swash_moments = surf_column_moments(column, point, row, anchor, dt, chop, count, false, 0u, 1u);
    }
    return surf_column_result(column, point, row, chop, ordinary, swash_moments, dt);
}

fn surf_column_result(column: SurfColumn, point: vec2<f32>, row: MapRow, chop: f32,
    ordinary: SurfMoments, swash_moments: SurfMoments, dt:f32) -> SurfPoint {
    var incident=ordinary.pulse;
    var change=vec3(0.);
    if SURF_RUNUP_ENABLED && incident>=1. {
        let side=dot(point-surf.transect.xy,vec2(-surf.transect.w,surf.transect.z));
        change=inlet_shift(inlet_modes(),side,dt);
        incident=1.+fract(incident-1.-change.x);
    }
    let depth = column.depth;
    let floor_depth = column.floor_depth;
    let swash = column.swash;
    var fade = column.fade;
    let ratio = column.ratio;
    let contour = column.contour;
    let support = column.support;
    var inner = column.inner;
    let field = ordinary.field;
    let variance = ordinary.variance;
    var horizontal = ordinary.horizontal;
    let amplitude = length(field);
    let phase = atan2(field.y, field.x);
    let index = 2.0 * amplitude / (surf.controls.y * floor_depth);
    let scale = min(1.0, 0.6 * max(0.0, depth + swash) / max(4.0 * sqrt(variance), 1.0e-30));
    let gradient = field.x * ordinary.re_vector + field.y * ordinary.im_vector;
    let gradient_length = length(gradient);
    var direction = gradient / max(gradient_length, 1.0e-20);
    let phase_step = gradient_length / max(dot(field, field), 1.0e-20);
    var height = field.x;
    var lip = 0.0;
    var section_throw = vec2(0.0);
    if fade > 0.0 && index > 0.0 {
        let section = surf_section(phase, index);
        height = mix(height, section.x * amplitude, fade);
        section_throw = section.y * amplitude * fade * direction;
        horizontal += section_throw;
        // Project the front-face tangent along its local direction of travel.
        // A forward departure alone also occurs on sections that never fold.
        let tangent = 1.0 + phase_step * amplitude * scale *
            (fade * section.z - chop * cos(phase));
        lip = smoothstep(0.0, 0.35, -tangent) * f32(section.y > 0.0);
    }
    // The swash is below the section's fade interval. Its leading-order
    // slope comes from the arriving phase and the local depth limiter.
    var height_per_depth = select(0.0, scale * height / max(depth + swash, 1e-20), scale < 1.0);
    var slope = -scale * ordinary.im_vector;
    var height_dt = scale * ordinary.rate.x;
    height *= scale;
    horizontal *= scale;
    section_throw *= scale;
    var jet = vec4(0.0);
    var agitation=0.0;
    var transport = vec4(0.0);
    var runup = vec3(0.0);
    var face_index = index;
    if incident >= 1.0 && abs(row.water.x-surf.reach.x)<0.0001 && depth>0.0 {
        let axis = surf.transect.zw;
        let pulse = pulse_at(point,incident-1.0, depth);
        let w = column.survey * pulse.weight * smoothstep(0.0,surf.reach.z,depth) * clamp(row.gains.x,0.0,1.0);
        inner *= 1.0-w;
        fade = mix(fade,1.0,w);
        direction = mix(direction, axis, w);
        height = mix(height,pulse.field.y,w);
        horizontal = mix(horizontal,pulse.field.x*axis,w);
        section_throw = mix(section_throw,pulse.field.x*axis,w);
        height_dt = mix(height_dt,pulse.field.w,w);
        lip = mix(lip,pulse.fold,w);
        jet = vec4(pulse.field.zw,pulse.shed*column.survey,pulse.hit*w);
        agitation=pulse.agitation;
        transport = vec4(pulse.field.zw, w*(1.0-inner),0.0);
        face_index = 1.0 + 0.35*pulse.fold*column.survey + jet.w;
    }
    if SURF_RUNUP_ENABLED && incident>=1.0 && abs(row.water.x-surf.reach.x)<0.0001 {
        let flow=beach_at(point,incident-1.0,change.yz);
        let w=flow.weight*column.survey*clamp(row.gains.x,0.0,1.0);
        if w>0.0 {
            let from_wave=transport.z*(1.0-w);
            let total=w+from_wave;
            transport=(transport*from_wave+vec4(flow.field.y,0.,0.,flow.field.z)*w)/total;
            transport.z=total;
            runup=vec3(w/total,flow.field.w,flow.label*w);
            height=mix(height,flow.field.x-depth,w);
            height_dt=mix(height_dt,flow.rates.z,w);
            slope=mix(slope,flow.rates.xy,w);
            height_per_depth=mix(height_per_depth,-1.,w);
            let turn=flow.turn*surf.transect.zw;
            horizontal=mix(horizontal,turn,w);
            section_throw=mix(section_throw,turn,w);
            lip*=1.0-w;
            inner*=1.0-w;
            direction=mix(direction,surf.transect.zw,w);
            agitation*=1.0-w;
            let burst=roller_release(swash_budget(flow.field.w));
            face_index+=w*(burst.y-jet.w);
            jet.w=mix(jet.w,burst.y,w);
            jet.z*=1.-w;
        }
    }
    var short_weight = 1.0;
    if support > 0.0 {
        horizontal *= 1.0 - inner;
        section_throw *= 1.0 - inner;
        if inner > 0.0 {
            let q = contour_phase(swash_moments, swash);
            let factor = SWASH_C * (depth + swash);
            height = mix(height, factor * q.x, inner);
            height_dt = mix(height_dt, factor * q.y, inner);
            height_per_depth = mix(height_per_depth, SWASH_C * q.x, inner);
            slope *= 1.0 - inner;
            fade *= 1.0 - inner;
            lip *= 1.0 - inner;
        }
        var thickness = depth + height;
        if ratio > 0.35 {
            let displaced = map_cell(point + horizontal);
            if displaced.inside {
                thickness = row.water.x - displaced.bed + height;
                let merge = support * smoothstep(0.35, 0.45, ratio)*(1.0-transport.z);
                let lift = merge * (swash_wet_floor(thickness, swash) - thickness);
                height += lift;
                thickness += lift;
            }
        }
        short_weight = contour_short_weight(depth, swash, contour.z, thickness);
    }
    return SurfPoint(vec3(horizontal.x, height, horizontal.y), face_index, phase,
        variance * (1.0 - scale * scale), variance, direction, fade, lip, short_weight,
        vec4(slope, height_dt, height_per_depth), section_throw, phase_step,jet,transport,runup,incident,agitation);
}
