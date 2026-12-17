// At a cloud lighting sample the visible fraction of the finite Sun
// varies continuously as it passes behind the planet. Clip a unit
// disc by the local horizon. Evaluate the air path once at the exposed
// segment's centroid. The point source operation stays unchanged.
fn environment_cloud_sun(world:vec3<f32>)->vec3<f32>{
    let p=world-atmosphere.camera_altitude.xyz+vec3(0.0,atmosphere.camera_altitude.w,0.0);
    let h=altitude(p);
    if h>H {return sun_irradiance(world);}
    let direction=atmosphere.sun_lux.xyz;
    let mu=dot(normalize(p+vec3(0.0,R,0.0)),direction);
    return environment_cloud_sun_at(h,mu);
}
fn environment_cloud_sun_at(h:f32,mu:f32)->vec3<f32>{
    let tangent=-sqrt(h*(2.0*R+h))/(R+h);
    // Convert the small angular radius to a change in elevation sine.
    let width=SUN_ANGULAR_RADIUS*R/(R+h);
    let centre=(mu-tangent)/width;
    if centre<=-1.0 {return vec3(0.0);}
    var area=1.0;
    var sample_mu=mu;
    if centre<1.0 {
        let chord=sqrt(max(0.0,1.0-centre*centre));
        let segment=max(0.0,acos(-centre)+centre*chord);
        area=segment/PI;
        let offset=min(1.0,2.0*chord*chord*chord/max(1e-8,3.0*segment));
        sample_mu=max(tangent,mu+width*offset);
    }
    let source=atmosphere.sun_lux.w*atmosphere.colour_pre_exposure.rgb;
    return area*source*sample_sun_transmittance(h,sample_mu,surface_transmittance,aerial_sampler);
}

// The cloud-provider variant extends only sky-ending rays; finite points keep
// the original cumulative-volume arithmetic, including its storage decoding.
fn environment_aerial(world_point: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    return environment_aerial_to_cloud(world_point,uv,0.0);
}

fn environment_aerial_to_cloud(world_point:vec3<f32>,uv:vec2<f32>,under:f32)->EnvironmentAerial{
    let offset=world_point-atmosphere.camera_altitude.xyz;
    let distance=length(offset);
    // Endpoint construction and length rounding at this scale can differ by
    // a few millimetres. Keep the finite branch through that boundary shell.
    if distance<=32000.01 { return environment_aerial_volume(world_point,uv); }
    let direction=offset/distance;
    let origin=vec3(0.0,atmosphere.camera_altitude.w,0.0);
    let height=origin.y;
    if blocked(height,direction.y) { return environment_aerial_volume(world_point,uv); }
    let end=origin+direction*min(distance,top_distance(height,direction.y));
    let end_height=min(H,altitude(end));
    let end_mu=dot(normalize(end+vec3(0.0,R,0.0)),direction);
    let infinity=sample_sun_transmittance(height,direction.y,surface_transmittance,aerial_sampler);
    let remaining=sample_sun_transmittance(end_height,end_mu,surface_transmittance,aerial_sampler);
    let transmission=clamp(infinity/max(remaining,vec3(1e-20)),vec3(0.0),vec3(1.0));
    let boundary=environment_aerial_volume(atmosphere.camera_altitude.xyz+direction*32000.0,uv);
    let at_boundary=origin+direction*32000.0;
    let boundary_mu=dot(normalize(at_boundary+vec3(0.0,R,0.0)),direction);
    let boundary_remaining=sample_sun_transmittance(altitude(at_boundary),boundary_mu,surface_transmittance,aerial_sampler);
    let boundary_transmission=clamp(infinity/max(boundary_remaining,vec3(1e-20)),vec3(0.0),vec3(1.0));
    let weight=clamp((boundary_transmission-transmission)/max(boundary_transmission-infinity,vec3(1e-8)),vec3(0.0),vec3(1.0));
    let far_w=clamp(dot(weight,vec3(0.2126,0.7152,0.0722)),0.0,1.0);
    let continued=boundary.transmission*clamp(transmission/max(boundary_transmission,vec3(1e-20)),vec3(0.0),vec3(1.0));
    let clear=mix(boundary.scatter,environment_far_sky(direction,uv),far_w);
    if under<=0.0 {return EnvironmentAerial(continued,clear);}
    // The clear sky includes light from beyond the deck. Continue
    // the mean source from the measured air out to the bank instead.
    // S = J (1-T) for constant J along the remaining optical path.
    let loss=max(vec3(0.0),boundary.transmission-continued);
    let source=boundary.scatter/max(vec3(1e-5),1.0-boundary.transmission);
    return EnvironmentAerial(continued,mix(clear,boundary.scatter+source*loss,under));
}

fn environment_aerial_volume(world_point: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    let sample=aerial_sample(length(world_point-atmosphere.camera_altitude.xyz),clamp(uv,vec2(0.0),vec2(1.0)));
    return EnvironmentAerial(sample.transmission,aerial_radiance(sample.scatter.rgb)+vec3(sample.night));
}

