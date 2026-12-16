// The same rays light the world and the player. Only the screen path has
// opaque stops, camera aerial perspective and the exposure storage scale.
@group(2) @binding(0) var<uniform> storm: FrontParams;
@group(2) @binding(1) var lit: texture_3d<f32>;
@group(2) @binding(2) var field_filter: sampler;
@group(2) @binding(3) var billows: texture_3d<f32>;
@group(2) @binding(4) var periodic_filter: sampler;
@group(2) @binding(5) var<uniform> cloud: CloudParams;

struct Passage {
    light: vec3<f32>,
    transmission: f32,
    distance: f32,
}

fn sample_bank(p:vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(lit,field_filter,frontal_uv(p,storm),0.0);
}

fn phase_hg(g:f32, mu:f32) -> f32 {
    let v=max(0.001,1.0+g*g-2.0*g*mu);
    return 0.07957747*(1.0-g*g)*inverseSqrt(v*v*v);
}

fn storm_trace(camera:vec3<f32>, direction:vec3<f32>, limit:f32, offset:f32, coarse:bool) -> Passage {
    let origin=frontal_position(camera,storm);
    let ray=frontal_direction(direction,storm);
    let bounds=front_interval(origin,ray,storm);
    let end=min(limit,bounds.y);
    var total=Passage(vec3(0.0),1.0,0.0);
    if end<=bounds.x || storm.minimum.w==0.0 {return total;}
    let sun=atmosphere.sun_lux.xyz;
    let mu=clamp(dot(storm.sun.xyz,ray),-1.0,1.0);
    let phase=0.76*phase_hg(0.69,mu)+0.24*phase_hg(-0.3,mu);
    let diffuse_phase=phase_hg(0.26,mu);
    let top_sun=sun_irradiance(vec3(camera.x,storm.origin.y+9700.0,camera.z));
    let low_sun=sun_irradiance(vec3(camera.x,storm.origin.y+1400.0,camera.z));
    let sky=environment_clear_sky_radiance(normalize(vec3(-0.53*sun.x,1.0,-0.53*sun.z)));
    let horizon=environment_clear_sky_radiance(normalize(vec3(0.15+sun.x,0.16,sun.z)));
    let ambient=mix(sky,horizon,0.23);
    let base_step=select(storm.direction.z,storm.direction.w,coarse);
    let step_limit=select(252u,88u,coarse);
    var distance=bounds.x;
    var weight=0.0;
    for (var i=0u;i<step_limit && distance<end && total.transmission>0.001;i++) {
        // A continuous step avoids visible layer boundaries as the
        // advancing cloud base crosses an integration interval.
        let stride=max(base_step, distance*select(0.0048,0.022,coarse));
        let span=min(max(stride,(end-distance)/f32(step_limit-i)),end-distance);
        let at=distance+span*offset;
        let p=origin+ray*at;
        let field=sample_bank(p);
        let support=field.r+field.a;
        let advance=mix(max(span,158.0),span,smoothstep(0.0,0.025,support));
        distance+=advance;
        if support<0.0005 {continue;}
        let altitude=clamp(p.y/10500.0,0.0,1.0);
        let flow=advect_billows(p,storm);
        let large=textureSampleLevel(billows,periodic_filter,flow/7600.0,0.0);
        let uvw=flow+380.0*(large.agb-0.5);
        let small=textureSampleLevel(billows,periodic_filter,uvw/3120.0,
                                      max(0.0,log2(max(1.0,at*0.0016)/24.0)));
        let breakup=0.58*large.r+0.42*small.r;
        let erosion=storm.detail.w*(breakup-0.49)*smoothstep(0.0,0.26,field.r);
        let cloud_mass=smoothstep(0.066,0.74,field.r+erosion);
        var rain=field.a;
        if rain>0.001 {
            // Columnar streaks travel with the storm rather than the eye.
            let veil=textureSampleLevel(billows,periodic_filter,
                vec3(p.x,p.y*0.18+storm.origin.w*0.18,p.z)/9500.0,0.0);
            rain*=0.65+0.72*veil.r;
        }
        let sigma=0.009*cloud_mass+0.00049*rain;
        if sigma<=0.0 { continue; }
        let solar=mix(low_sun,top_sun,altitude);
        let direct=min(1.0,field.g/support);
        let sky_view=min(1.0,field.b/support);
        // The large transport is cached. Near a billow, resolve the light
        // gradient that a filtered light voxel does not retain.
        var relief=1.0;
        if !coarse && cloud_mass>0.001 {
            let neighbor=textureSampleLevel(billows,periodic_filter,(uvw+storm.sun.xyz*128.0)/3120.0,0.0);
            relief=clamp(1.0+1.45*(small.r-neighbor.r),0.36,1.52);
        }
        let beam=pow(direct,6.65)*relief;
        let multiple=pow(direct,1.7)*0.073*relief+0.042*direct;
        let lit_cloud=solar*(beam*phase+multiple*(0.62+diffuse_phase*4.8))
                    + ambient*(0.17+0.62*sky_view+0.14*altitude);
        let lit_rain=ambient*(0.28+0.38*sky_view)+solar*phase*direct*0.35;
        let source=mix(lit_cloud,lit_rain,clamp(0.00049*rain/sigma,0.0,1.0));
        let opacity=1.0-exp(-sigma*min(advance,end-distance+advance));
        let removed=total.transmission*opacity;
        total.light+=removed*source;
        total.transmission*=1.0-opacity;
        weight+=removed*at;
    }
    total.distance=weight/max(1e-8,1.0-total.transmission);
    return total;
}
