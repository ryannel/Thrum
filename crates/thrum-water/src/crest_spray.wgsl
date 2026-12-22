@group(1) @binding(0) var spray_depth: texture_depth_2d;

struct SprayVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) coverage: f32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) seed: f32,
}

// A parcel carries a short fan of mist and droplets. Resolve their
// ballistic paths at presentation time, with no particle readback.
fn spray_fan(parcel: SprayParcel, vertex: u32, age: f32, life: f32, empty: SprayVertex) -> SprayVertex {
    let code = parcel.drift_cover_seed.w;
    let base = fract(code);
    let fan = vertex / 6u;
    let h = fract(vec3(11.9, 47.7, 27.1) * base + f32(fan) * vec3(0.319, 0.741, 0.215));
    let flung=code>=BOW_FAN;
    let strike=code>=384.0 && !flung;
    let rim=code>=256.0 && code<384.0;
    let contact=(code>=128.0 && code<192.0) || flung;
    let crown=code>=64.0;
    let shore=code>=4.0 && !crown;
    // Six diameter classes (0.10, 0.20, 0.40, 0.80, 1.4 and 2.4 mm).
    // Representative terminal speeds in air at 20 C from table 3-1,
    // NASA 19790017494. A constant effective drag matches the fall speed
    // of each class. It approximates the drag just after ejection.
    let bin=min(fan,5u);
    let mist_classes = 3u;
    let drops = bin >= mist_classes;
    let terminal=array(0.256,0.710,1.60,3.25,5.17,7.27)[bin];
    let radial = 2.0 * h.xy - 1.0;
    let wind=foam_settings.time_wind.zw;
    let relative=parcel.drift_cover_seed.xy-wind;
    // The overturning edge has its own moving release points. Estimate
    // initial velocity spread from the dynamic pressure of the passing
    // air, then integrate with each diameter's own wind response.
    let spread_speed=sqrt(1.225/1000.0)*length(relative);
    let family = select(select(4., 64., crown), 128., contact);
    let origin = select(select(family, 384., strike), BOW_FAN, flung);
    let kick = select((floor(code) - origin) * 0.25, spread_speed, rim);
    var lift=select(kick*(0.47+0.47*h.z),(floor(code)-320.0)*0.25+(2.0*h.z-1.0)*spread_speed,rim);
    var velocity=parcel.drift_cover_seed.xy+select(0.25,1.0,rim)*kick*radial;
    if flung {
        // The hull already supplied the spread in its own frame.
        velocity = parcel.drift_cover_seed.xy;
        lift = kick * (0.68 + 0.32 * h.z);
    } else if strike {
        // A grazing collision ejects water primarily along the receiving
        // surface. A steeper one opens a wider fan. Rotate the velocity,
        // keeping the speed of the incident water in the local frame.
        let plane=length(parcel.drift_cover_seed.xy);
        let speed=length(vec2(plane,kick));
        let angle=min(1.57079633,2.*h.z*atan2(kick,max(0.001,plane)));
        let forward=parcel.drift_cover_seed.xy/max(0.001,plane);
        let sideways=vec2(-forward.y,forward.x);
        let yaw=radial.y*atan2(kick,max(0.001,plane));
        velocity=speed*cos(angle)*(cos(yaw)*forward+sin(yaw)*sideways);
        lift=speed*sin(angle);
    }
    let seconds=age-select(0.04,0.0,rim || strike)*h.y;
    if seconds < 0.0 { return empty; }
    let progress = seconds / life;
    let envelope = smoothstep(0.0, 0.055, progress) * (1.0 - smoothstep(0.35, 1.0, progress));
    let alpha = envelope * parcel.drift_cover_seed.z * select(1.0,0.74,contact && !drops);
    if alpha < 0.014 { return empty; }
    let tau=terminal/9.81;
    // A plunging jet first throws a connected sheet. While the pocket
    // feeds it the material follows gravity together. Approximate
    // fragmentation over one passage of the jet across the cavity.
    // Individual drops then inherit position and velocity continuously.
    let detach=bitcast<f32>(foam_settings.window.z)*(0.5+0.5*h.x);
    // A bow fan travels with the sheet for part of its ascent.
    // Applying air drag at the hull would carry fine mist through it.
    let separate = select(detach, (0.45 + 0.45 * h.x) * lift / 9.81, flung);
    let linked = select(0., min(seconds, separate), strike || flung);
    let free=seconds-linked;
    let drag=exp(-free/tau);
    let travel=tau*(1.0-drag);
    // A contact fan starts at the sampled waterline. Its angular spread
    // opens over the flight instead of appearing a radius off the hull.
    let wide=select(0.13,min(0.13,0.25*kick*seconds),shore);
    let width=select(select(wide,0.04,rim || strike),min(0.10,0.66*seconds),contact);
    let drift=velocity*linked+wind*free+(velocity-wind)*travel+width*radial;
    let departure=lift-9.81*linked;
    let rise=linked*(lift-4.905*linked)+(departure+9.81*tau)*travel-9.81*tau*free;
    // One air fluctuation per rim parcel. Each diameter responds to
    // that same fluctuation through its own drag time. The coefficient
    // of wind in the flight above is free - travel, initially zero.
    let gust = select(vec3(0.), 2. * fract(base * vec3(17., 29., 41.)) - 1., rim) * spread_speed;
    let wind_time = free - travel;
    let world = parcel.origin_time.xyz + vec3(drift.x, rise, drift.y) + gust * wind_time;
    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.12 { return empty; }
    let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex % 6u];
    let plane=wind+(velocity-wind)*drag;
    let velocity3 = vec3(plane.x, (departure+9.81*tau)*drag-9.81*tau, plane.y) + gust * (1. - drag);
    // Each plume is a population. Propagate its spread by the
    // derivative of the trajectory with respect to the drag time.
    // Rain-sized drops instead sweep their path during the exposure.
    let sensitivity=1.0-drag*(1.0+free/tau);
    let dx=(velocity-wind)*sensitivity;
    let dy=(departure+terminal)*sensitivity+9.81*(travel-free);
    let spread = 0.36 * tau * (vec3(dx.x, dy, dx.y) - gust * sensitivity);
    let exposure=0.25*water.crest_now.group.w;
    // A continuous column has a range of release ages. Stretch
    // the fine plume along its flight as it leaves the outlet.
    let trail=select(vec3(0.),velocity3*min(0.065,seconds*0.5),shore);
    let extent=select(spread+trail,velocity3*exposure,drops);
    let tip=view.view_proj*vec4(world+extent,1.0);
    let projected=tip.xy/max(0.1,tip.w)-clip.xy/clip.w;
    let m=view.view_proj;
    let lens=length(vec3(m[0].y,m[1].y,m[2].y));
    let aspect=length(vec3(m[0].x,m[1].x,m[2].x))/max(1e-6,lens);
    let screen_extent=projected*vec2(1.0,aspect);
    let axis=normalize(screen_extent+vec2(0.000001,0.0));
    let normal=vec2(-axis.y,axis.x);
    let expansion=0.19*kick*travel;
    let half_wave=3.14159265*sqrt(0.0728/(1000.0*9.81));
    let spreading=length(vec2(half_wave,spread_speed*travel));
    let jet=select(0.28,min(0.24,0.08+0.33*kick*seconds),shore);
    let plume=select(select(select(jet,0.19,crown),0.105,contact)+expansion,spreading,rim);
    let bundle=0.0045+0.006*h.x;
    let radius=select(plume,bundle,drops)*lens/clip.w;
    var major = min(0.32, radius + length(screen_extent) / aspect);
    var minor = min(0.32, radius);
    if rim && !drops {
        // The launch spread saturates as fine mist comes up to wind
        // speed. Air motion then mixes it across the flight. Use the
        // relative excursion of opposite gusts as a width scale.
        // Redistribute the same projected area towards a round puff.
        let area = major * minor;
        let eddy = 2. * spread_speed * wind_time * lens / clip.w;
        let room = minor * (major - minor);
        let mix_fraction = eddy * eddy / max(room + eddy * eddy, 1.e-12);
        minor = sqrt(minor * minor + mix_fraction * room);
        major = area / max(minor, 1.e-10);
    }
    // A long streak has the same optical cross section as the bundle.
    var density = select(1.0, minor / max(major, 1.e-6), drops || shore);
    if strike && !drops {
        // Each of the three mist classes spans part of the fan. Let
        // their directions spread for the same flight as their centres,
        // up to one plume radius. Bound the covered area to twice the
        // original and dilute the mist to keep its optical cross section.
        let area = major * minor;
        let spread_radius = (linked + travel) * (kick / f32(mist_classes)) * lens / clip.w;
        let grown = length(vec2(minor, min(minor, spread_radius)));
        major = min(0.32, major + (grown - minor));
        minor = min(0.32, grown);
        density = area / max(major * minor, 1.e-10);
    }
    let ndc=(corner.x*major*axis+corner.y*minor*normal)*vec2(aspect,1.0);
    clip=vec4(clip.xy+ndc*clip.w,clip.zw);
    let kind=select(2.0,4.0,drops);
    return SprayVertex(clip, corner, density * alpha * smoothstep(0.19, 1.30, clip.w), world, kind + h.z);
}

// The earliest sheet of a vertical impact leaves the surface as an
// expanding annulus. Its edge and detached drops follow the same launch.
fn impact_sheet(parcel: SprayParcel, lane:u32,vertex:u32,age:f32)->SprayVertex{
    let uv=array(vec2(0.0,0.0),vec2(1.0,0.0),vec2(0.0,1.0),
                 vec2(0.0,1.0),vec2(1.0,0.0),vec2(1.0,1.0))[vertex];
    let ring=f32(lane)+uv.x;
    let a=6.2831853*ring/f32(FAN_COUNT);
    let direction=vec2(cos(a),sin(a));
    let radius=parcel.drift_cover_seed.x;
    let u=parcel.drift_cover_seed.y;
    let noise=fract(parcel.drift_cover_seed.w);
    let phase=19.0*noise;
    let edge=0.76+0.12*sin(7.0*a+phase)+0.08*cos(13.0*a-1.6*phase)+0.045*sin(27.0*a-2.0*phase);
    let speed=u*edge;
    let lift=age*(speed-4.905*age);
    let t=age*u/max(0.01,radius);
    let span=radius*(0.39+0.38*uv.y+0.29*log(1.0+t))+age*u*uv.y*0.19;
    let y=mix(-0.2*radius,max(-0.1*radius,lift),uv.y);
    let world=parcel.origin_time.xyz+vec3(span*direction.x,y,span*direction.y);
    let clip=view.view_proj*vec4(world,1.0);
    let fading=smoothstep(0.0,0.12*radius,lift)*(1.0-smoothstep(0.85,3.8,t));
    return SprayVertex(clip,vec2(a,uv.y),fading*parcel.drift_cover_seed.z,world,7.0+noise);
}

fn impact_vertex(parcel:SprayParcel,instance:u32,vertex:u32,age:f32,life:f32,empty:SprayVertex)->SprayVertex{
    let lane=instance%FAN_COUNT;
    if vertex<6u {return impact_sheet(parcel,lane,vertex,age);}
    let u=parcel.drift_cover_seed.y;
    let r=parcel.drift_cover_seed.x;
    let key=fract(parcel.drift_cover_seed.w);
    let p=fract(vec3(0.618,0.324,0.143)*f32(lane)+key*vec3(3.21,6.17,0.4));
    let theta=6.2831853*(f32(lane)+p.x)/f32(FAN_COUNT);
    let radial=vec2(cos(theta),sin(theta));
    let centre=vertex>=30u;
    let lift=u*select(0.74+0.74*p.z,0.88+0.47*p.y,centre);
    let start=select(0.0,sqrt(r/9.81),centre);
    if age<start {return empty;}
    let origin=parcel.origin_time.xyz+vec3(radial.x,0.0,radial.y)*r*select(0.54+0.32*p.y,0.08,centre);
    let launch=radial*u*select(0.24+0.52*p.x,0.09,centre);
    let density=select(0.21,0.91,vertex>=12u)*parcel.drift_cover_seed.z;
    let kick=128.0+clamp(round(lift*4.0),1.0,40.0)+p.x;
    let fan=SprayParcel(vec4(origin,0.0),vec4(launch,density,kick));
    return spray_fan(fan,vertex+6u,age-start,min(life-start,2.0*lift/9.81),empty);
}

// Six intervals between adjacent stations. Three follow the high
// edge of the spray, three follow the lower part rolling out with the
// bow. The other lanes still resolve independent drops in the wind.
fn bow_sheet(parcel: SprayParcel, index: u32, vertex: u32, blank: SprayVertex) -> SprayVertex {
    let id = u32(parcel.drift_cover_seed.w - BOW_CODE);
    let lane = id % FAN_COUNT;
    let source = id / FAN_COUNT;
    let at = lane / 2u;
    if at + 1u >= BOW_STATIONS || source >= foam_settings.banks.z { return blank; }
    let hull = foam_settings.hulls[source];
    if hull.extent_rate.w <= 0. || hull.extent_rate.z <= 0. { return blank; }
    let next = foam_stocks.spray[index + 2u];
    if next.drift_cover_seed.w != parcel.drift_cover_seed.w + 2. ||
       next.origin_time.w != parcel.origin_time.w { return blank; }
    // A replacement body can reuse the bank on a held frame. Reject
    // an implausible jump for the entire strip, never one triangle tip.
    let bow = bow_section(hull, lane);
    let anchor = bow.point;
    let age = foam_settings.hold.y - parcel.origin_time.w;
    let predicted = parcel.origin_time.xz + bow.velocity * age;
    if distance(anchor, predicted) > hull.extent_rate.y { return blank; }
    let corner = array(vec2(0.,0.), vec2(1.,0.), vec2(0.,1.),
        vec2(0.,1.), vec2(1.,0.), vec2(1.,1.))[vertex % 6u];
    let span = (f32(at) + corner.x) / f32(BOW_STATIONS - 1u);
    let low = vertex < 18u;
    let t = array(0., 0.19, 0.41, 0.85)[(vertex / 6u) % 3u + u32(corner.y)];
    let adjacent = bow_section(hull, lane + 2u);
    let start = mix(anchor, adjacent.point, corner.x);
    let level = mix(parcel.origin_time.y, next.origin_time.y, corner.x);
    let velocity = mix(parcel.drift_cover_seed.xyz, next.drift_cover_seed.xyz, corner.x);
    var drift = velocity.xy;
    var lift = velocity.z;
    if low {
        // Turn part of the upward head outwards. Tangential flow
        // is unchanged and both arcs have the same squared speed.
        let normal = mix(bow.normal, adjacent.normal, corner.x);
        let outflow = dot(drift, normal);
        let lateral = sqrt(outflow * outflow + 0.40 * lift * lift);
        drift += normal * (lateral - outflow);
        lift *= sqrt(0.60);
    }
    let seconds = (2. * lift / 9.81) * t;
    let xz = start + drift * seconds;
    let y = level + seconds * (lift - 4.905 * seconds);
    let p = vec3(xz.x, y, xz.y);
    // A connected triangle can cross the eye plane. Leave homogeneous
    // clipping to the rasterizer. Replacing just one vertex stretches it.
    let clip = view.view_proj * vec4(p, 1.);
    let strength = smoothstep(0.15, 0.87, velocity.z) * (1. - smoothstep(0.36, 0.85, t))
        * smoothstep(0., select(0.068, 0.14, low), span);
    let side = select(-1., 1., (lane & 1u) != 0u);
    let coord = side * span * hull.extent_rate.x;
    return SprayVertex(clip, vec2(coord, seconds), strength, p, 8.);
}

@vertex fn spray_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> SprayVertex {
    let blank = SprayVertex(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, vec3(0.0), 0.0);
    let parcel = foam_stocks.spray[instance];
    let seed = parcel.drift_cover_seed.w;
    let life = spray_life(seed);
    let age = foam_settings.hold.y - parcel.origin_time.w;
    if age < 0.0 || age >= life { return blank; }
    if seed >= BOW_CODE { return bow_sheet(parcel, instance, vertex, blank); }
    if parcel.drift_cover_seed.z == 0.0 { return blank; }
    if seed >= 256.0 {return spray_fan(parcel,vertex,age,life,blank);}
    if seed >= 192.0 {return impact_vertex(parcel,instance,vertex,age,life,blank);}
    if seed >= 2.0 { return spray_fan(parcel, vertex, age, life, blank); }
    let progress = age / life;
    let envelope = smoothstep(0.0, 0.12, progress) * (1.0 - smoothstep(0.55, 1.0, progress));
    let coverage = parcel.drift_cover_seed.z * envelope;
    if coverage < 0.01 { return blank; }
    let velocity = parcel.drift_cover_seed.xy;
    let drift = velocity * age;
    let rise = 0.18 + age * (5.0 - 2.2 * age);
    let world = parcel.origin_time.xyz + vec3(drift.x, rise, drift.y);
    var clip = view.view_proj * vec4(world, 1.0);
    if clip.w <= 0.1 { return blank; }
    let corner = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0))[vertex];
    let along = normalize(velocity + vec2(0.00001));
    let tip = view.view_proj * vec4(world + vec3(along.x, 0.29, along.y), 1.0);
    let projected = tip.xy / max(0.1, tip.w) - clip.xy / clip.w;
    let axis = projected / max(0.0001, length(projected));
    let normal = vec2(-axis.y, axis.x);
    let half_angle = min(vec2(0.025, 0.009), vec2(1.55, 0.55) *
        (0.30 + 0.55 * progress) / clip.w);
    let ndc = corner.x * half_angle.x * axis + corner.y * half_angle.y * normal;
    clip = vec4(clip.xy + ndc * clip.w, clip.zw);
    return SprayVertex(clip, corner, coverage, world, seed);
}

@fragment fn spray_fragment(input: SprayVertex) -> Output {
    let world_dx = dpdx(input.world);
    let world_dy = dpdy(input.world);
    let local_span = fwidth(input.local);
    let dims = vec2<i32>(textureDimensions(spray_depth));
    let at = clamp(vec2<i32>(input.clip.xy), vec2(0), dims - 1);
    if input.clip.z < textureLoad(spray_depth, at, 0) - 0.000001 || water_at_lens(at) { discard; }
    let along = 0.5 + 0.5 * input.local.x;
    let curl = 0.20 * sin(4.0 * along + input.seed * 6.28);
    let width = (0.24 + 0.51 * along) * (1.0 - smoothstep(0.80, 1.0, along));
    let silhouette = 1.0 - smoothstep(0.0, width + 0.01, abs(input.local.y - curl));
    let broken = mix(0.15, 1.0,
        foam_noise(input.local * vec2(4.5, 9.0) + 17.0 * input.seed));
    var cover = 0.76 * input.coverage * broken * silhouette * smoothstep(0.0, 0.17, along);
    var attached = vec3(0.);
    if input.seed >= 8. {
        // Trace the fragments to their release time so the tears
        // sweep away from the hull as the connected film breaks up.
        let arc = vec2(input.local.x, foam_settings.hold.y - input.local.y);
        let footprint = max(local_span, vec2(0., water.crest_now.group.w));
        let widths = vec3(dot(footprint, vec2(4.1, 6.3)),
            dot(footprint, vec2(16.7, 11.7)), dot(footprint, vec2(49., 24.)));
        let contrast = inverseSqrt(1. + widths * widths);
        let envelope = (foam_noise(arc * vec2(4.1, 6.3)) - 0.5) * contrast.x;
        let small = (foam_noise(arc * vec2(16.7, 11.7) + 1.4 * envelope) - 0.5) * contrast.y;
        let fibre = (foam_noise(arc * vec2(49., 24.) + 1.1 * small) - 0.5) * contrast.z;
        let breakup = dot(vec3(envelope, small, fibre), vec3(0.24, 0.34, 0.42));
        let age = input.local.y - 0.17 * envelope;
        let connected = 1. - smoothstep(0.23, 0.41, age - 0.15 * small);
        let edge = 1. - smoothstep(0.055, 0.31, age);
        let density = smoothstep(-0.074, 0.076, breakup + 0.10 * edge - 0.036);
        attached = vec3(edge, small, fibre);
        let full = input.coverage * connected * mix(0.61 * density * density, 0.51 + 0.48 * density, edge);
        // Split optical depth evenly. Where the arcs coincide at
        // their root the combined coverage is still the original fill.
        cover = 1. - sqrt(max(0., 1. - full));
    } else if input.seed>=7.0 {
        let arc=input.local;
        let edge=foam_noise(arc*vec2(8.3,1.1)+fract(input.seed)*13.0);
        let streak=foam_noise(arc*vec2(29.3,2.1)+fract(input.seed)*41.0);
        let film=0.13+0.36*edge*edge+0.35*streak*streak;
        let torn=smoothstep(0.19,0.49,0.7*edge+0.3*streak+0.33*(1.0-arc.y));
        let rim=smoothstep(0.81,0.99,arc.y);
        cover=input.coverage*torn*(film+0.29*rim);
    }else if input.seed >= 2.0 {
        let p = input.local;
        let r = dot(p,p);
        let seed = fract(input.seed);
        if input.seed >= 4.0 {
            cover = input.coverage * (1.0 - smoothstep(0.05, 0.93, r));
        } else {
            let contour = foam_noise(p * vec2(2.7, 3.7) + seed * 31.0);
            let grain = foam_noise(p * vec2(14.5, 17.2) + seed * 59.0);
            // A translucent plume with a diffuse root and sparse streaks
            // farther from the release. Preserve the gaps between droplets.
            let torn = smoothstep(0.21, 0.79, 0.45 * contour + 0.32 * grain + 0.23 * broken);
            let veil = 1.0 - smoothstep(0.0, 0.53 + 0.47 * contour, r);
            let flecks = smoothstep(0.69, 0.82, 0.77 * grain + 0.23 * broken);
            let veil_cover = (0.058 + 0.70 * torn * torn) * veil;
            cover = input.coverage * (veil_cover + 0.43 * flecks * veil);
        }
    }
    if cover < 0.006 { discard; }
    let sun=environment_sun_direction();
    let direct=water_sun(input.world)*point_sun_visibility(input.world);
    let diffuse=environment_diffuse(vec3(0.0,1.0,0.0));
    var irradiance=diffuse+direct*max(sun.y,0.0);
    if input.seed>=2.0 && (input.seed<7.0 || input.seed>=8.0) {
        // The small airborne scatterers see the solar disk even at a
        // grazing elevation. Blend diffuse multiple scattering with a
        // normalized forward lobe, strongest when viewed into the Sun.
        let v=normalize(input.world-view.camera_xyz_time.xyz);
        let g=0.68;
        let t=max(0.01,1.0+g*g-2.0*g*dot(sun,v));
        let phase=(1.0-g*g)/(t*sqrt(t));
        irradiance=diffuse+direct*mix(0.75,phase*0.25,0.62);
    }
    var mist=vec3(0.89,0.93,0.96)*irradiance/3.14159265;
    if input.seed >= 8. && attached.x > 0. {
        let v = normalize(view.camera_xyz_time.xyz - input.world);
        let face = cross(world_dx, world_dy);
        let sheet = face * inverseSqrt(max(1e-24, dot(face, face)));
        let up = select(-sheet, sheet, sheet.y > 0.);
        let n = normalize(up + vec3(attached.y, 0.32, attached.z));
        let reflected = reflect(-v, n);
        let sky = environment_sky_radiance(normalize(vec3(reflected.x, max(0.01, reflected.y), reflected.z)));
        let foam = (environment_diffuse(n) + direct * max(0., dot(n, sun))) * froth(1.);
        let film = mix(foam, sky, water_fresnel(abs(dot(n, v))));
        mist = mix(mist, film, attached.x * 0.80);
    }
    let uv = input.clip.xy * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(input.world, uv);
    let lit = (mist * air.transmission + air.scatter) * environment_storage_scale();
    // The depth and velocity still belong to the opaque sheet visible
    // through the parcel. Admit fresh spray via the reactive attachment.
    return Output(vec4(lit, cover),vec2(0.0),min(1.0,3.0*sqrt(cover)));
}
