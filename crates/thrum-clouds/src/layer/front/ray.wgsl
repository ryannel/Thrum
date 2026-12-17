// The same rays light the world and the player. Only the screen path has
// opaque stops, camera aerial perspective and the exposure storage scale.
@group(2) @binding(0) var<uniform> storm: FrontParams;
@group(2) @binding(1) var lit: texture_3d<f32>;
@group(2) @binding(2) var field_filter: sampler;
@group(2) @binding(3) var billows: texture_3d<f32>;
@group(2) @binding(4) var periodic_filter: sampler;
@group(2) @binding(5) var<uniform> cloud: CloudParams;
@group(2) @binding(8) var phases: texture_3d<f32>;
@group(2) @binding(9) var air_light: texture_3d<f32>;

struct Passage {
    light: vec3<f32>,
    transmission: f32,
    distance: f32,
    thermal: f32,
}

fn sample_bank(p:vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(lit,field_filter,frontal_uv(p,storm),0.0);
}

fn phase_hg(g:f32, mu:f32) -> f32 {
    let v=max(0.001,1.0+g*g-2.0*g*mu);
    return 0.07957747*(1.0-g*g)*inverseSqrt(v*v*v);
}

// Integrate the upper hemisphere with two Gauss nodes in elevation
// cosine and six midpoints around each ring. The clear sky LUT is
// symmetric about the solar plane, so paired directions share a lookup.
// Moving with the Sun avoids bright flashes as its aureole crosses a tap.
fn sky_ring(axis:vec2<f32>, up:f32)->vec3<f32>{
    let horizontal=axis*sqrt(1.0-up*up);
    let tangent=vec2(-horizontal.y,horizontal.x);
    let near=tangent*0.5+horizontal*0.8660254;
    let far=tangent*0.5-horizontal*0.8660254;
    return environment_clear_sky_radiance(vec3(near.x,up,near.y))
          +environment_clear_sky_radiance(vec3(tangent.x,up,tangent.y))
          +environment_clear_sky_radiance(vec3(far.x,up,far.y));
}

fn sky_incident()->vec3<f32>{
    let sun=atmosphere.sun_lux.xz;
    let radius=length(sun);
    let axis=select(vec2(1.0,0.0),sun/max(radius,1e-6),radius>1e-6);
    return (sky_ring(axis,0.21132486)+sky_ring(axis,0.78867513))*(1.0/6.0);
}

fn cloud_density(amount:f32, variation:f32, detail:f32)->f32{
    return smoothstep(0.066,0.74,amount+detail*(variation-0.51));
}

fn liquid_variation(large:f32, small:vec4<f32>)->f32{
    return 0.55*large+0.35*small.r+0.10*small.g;
}

// Re-evaluate the shortest segment of each lighting path at the
// resolution of the view. Keep the same filtered water amount on
// either side, changing only the unresolved part of the density.
fn neighbor_mass(flow:vec3<f32>, uvw:vec3<f32>, offset:vec3<f32>,
                 amount:f32, detail:f32, large:f32, lod:vec2<f32>)->f32{
    // At reduced quality share the already-filtered broad billow
    // across the short segment. Retain the directional fine sample.
    var a=large;
    if storm.detail.w>2.0 {
        a=textureSampleLevel(billows,periodic_filter,(flow+offset)/7600.0,lod.x).r;
    }
    let b=textureSampleLevel(billows,periodic_filter,(uvw+offset)/3120.0,lod.y);
    return cloud_density(amount,liquid_variation(a,b),detail);
}

fn storm_trace(camera:vec3<f32>, direction:vec3<f32>, limit:f32, offset:f32, coarse:bool) -> Passage {
    let origin=frontal_position(camera,storm);
    let ray=frontal_direction(direction,storm);
    let bounds=intervals(origin,ray,storm);
    let end=min(limit,bounds.y);
    var total=Passage(vec3(0.0),1.0,0.0,0.0);
    if end<=bounds.x {return total;}
    let bank=box_interval(origin,ray,storm.occupied[0].xyz,storm.occupied[1].xyz,end);
    let valid=storm.minimum.w>0.0 && bank.x<bank.y;
    // The shallow layer fades by horizontal distance. A slanted ray
    // through overlapping volumes can reach it past half a period of
    // travel. Only its vertical limits can shorten this combined march.
    let air_span=air_segment(origin,ray,storm,end);
    let stop=max(select(0.0,bank.y,valid),select(0.0,air_span.y,air_span.x<air_span.y));
    if stop<=bounds.x {return total;}
    let mu=clamp(dot(storm.sun.xyz,ray),-1.0,1.0);
    // Scattering orders broaden and photons find shorter paths as
    // directionality is lost. Evaluate each normalised phase once per ray.
    let phase=0.84*phase_hg(0.74,mu)+0.16*phase_hg(-0.27,mu);
    let secondary=0.61*phase_hg(0.47,mu);
    let diffuse=0.34*phase_hg(0.22,mu);
    let ambient=sky_incident();
    // The lower hemisphere of the atmosphere lookup already includes
    // the illuminated ground. The outgoing light lobe favours the sky
    // above for a viewer below the cloud.
    let lower=environment_clear_sky_radiance(vec3(0.0,-1.0,0.0));
    let backscatter=0.5-0.25*ray.y;
    let datum=vec3(camera.x,storm.origin.y,camera.z);
    let low_sun=sun_irradiance(datum+vec3(0.0,550.0,0.0));
    let mid_sun=sun_irradiance(datum+vec3(0.0,3700.0,0.0));
    let top_sun=sun_irradiance(datum+vec3(0.0,11300.0,0.0));
    let base_step=select(storm.direction.z,storm.direction.w,coarse);
    let step_limit=select(252u,88u,coarse);
    // A residual useful for ordinary sky can still transmit a glaring
    // solar disc. In its neighbourhood integrate down below half-float
    // range, including the surrounding taps of the coarsest sky filter.
    // Rays that exit sooner retain their measured Beer transmission.
    let cutoff=select(0.001,1.0e-8,mu>0.996);
    // Even the longest visible interval must fit the sample budget.
    // The lower bound grows geometrically. Spend small steps on nearby
    // structure and allow the far cells to cover a longer path.
    let slope=select(0.009,0.022,coarse);
    let initial=(end-bounds.x)*slope/(pow(1.0+slope,f32(step_limit))-1.0);
    let width_per_metre=select(1.0/f32(max(1u,cloud.active_extent.y)),0.022,coarse);
    let texels_per_metre=f32(textureDimensions(billows,0).x)/vec2(7600.0,3120.0);
    var distance=bounds.x;
    var weight=0.0;
    for (var i=0u;i<step_limit && distance<min(stop,end) && total.transmission>cutoff;i++) {
        if distance>=bounds.z && distance<bounds.w {
            distance=bounds.w;
            if distance>=end {break;}
        }
        // A continuous step avoids visible layer boundaries as the
        // advancing cloud base crosses an integration interval.
        let stride=max(base_step, distance*select(0.0048,0.022,coarse));
        let required=initial+slope*(distance-bounds.x);
        // Absorb any accumulated floating point error on the last tap.
        let span=select(min(max(stride,required),end-distance),end-distance,i+1u==step_limit);
        let at=distance+span*offset;
        let p=origin+ray*at;
        // Keep the original stepping phase across clear prefixes. The
        // dynamic bound can change abruptly when a new cell appears.
        var field=vec4(0.0);
        if valid && at>=bank.x && at<=bank.y {field=sample_bank(p);}
        // Reconstruct water and rain separately only where they can
        // overlap. This retains four channels per cached lighting cell.
        var rain=0.0;
        if field.r>0.0 && p.y<storm.lift.w {
            rain=min(field.r,textureSampleLevel(phases,field_filter,frontal_uv(p,storm),0.0).a);
            field.r-=rain;
        }
        let air=air_uv(p,storm);
        var thermal=false;
        if air.y>0.0 && air.y<1.0 {
            let other=textureSampleLevel(air_light,periodic_filter,air,0.0)*fading(p,storm);
            if other.r>field.r {
                // Both volumes contain water. Keep the denser parcel,
                // plus the fraction of falling rain still visible through it.
                let support=field.r+rain;
                rain*=(1.0-other.r)/max(1e-6,1.0-field.r);
                let paths=field.gb*(rain/max(1e-6,support));
                field=vec4(other.r,other.gb+paths,other.a);
                thermal=true;
            }
        }
        let support=field.r+rain;
        let advance=mix(max(span,158.0),span,smoothstep(0.0,0.025,support));
        distance+=advance;
        if support<0.0005 {continue;}
        let altitude=clamp(p.y/10500.0,0.0,1.0);
        let eddy=vec3(p.x+storm.air.x,p.y-storm.lift.z,p.z+storm.air.y);
        let flow=select(advect_billows(p,storm),eddy,thermal);
        // A trilinear tap covers two texels per axis. Match the variance
        // of a box-filtered mip plus linear interpolation to the length
        // of the integration segment and the pixel width in the other axes.
        let width=at*width_per_metre;
        let footprint=sqrt(span*span+2.0*width*width)/3.0;
        let lod=max(vec2(0.0),log2(footprint*texels_per_metre));
        let large=textureSampleLevel(billows,periodic_filter,flow/7600.0,lod.x);
        let uvw=flow+vec3(380.0,152.0,60.8)*(large.agb-0.5);
        let small=textureSampleLevel(billows,periodic_filter,uvw/3120.0,lod.y);
        var breakup=liquid_variation(large.r,small);
        var ice=0.0;
        if !thermal && p.y>storm.phases.w && field.r>0.0 {
            // Liquid towers can protrude through the spreading ice.
            // Only use the stretched texture in the exposed anvil.
            let parts=textureSampleLevel(phases,field_filter,frontal_uv(p,storm),0.0);
            ice=clamp((0.68*parts.g-parts.r)/field.r,0.0,1.0);
            if ice>0.001 {
                let strand=textureSampleLevel(billows,periodic_filter,ice_coordinates(p,storm)/3900.0,0.0);
                breakup=mix(breakup,strand.r,ice);
            }
        }
        // A larger water core mixes across a smaller fraction of its
        // width. Keep the highest contrast on the partially mixed edge.
        let detail=(0.84+0.42*(1.0-ice)*(1.0-field.r))*smoothstep(0.0,0.26,field.r);
        let cloud_mass=cloud_density(field.r,breakup,detail);
        if rain>0.001 {
            // Follow the same sloping characteristic as the deposited
            // shaft. At every height recover the point of release.
            let fraction=clamp(1.0-p.y*storm.phases.z,0.0,1.0);
            let release=p.xz-storm.phases.xy*fraction;
            let veil=textureSampleLevel(billows,periodic_filter,
                vec3(release.x,(p.y+storm.origin.w)*0.18,release.y)/6400.0,0.0);
            // The volume supplies the coherent shaft. Mix out release-point
            // variations as the drop travels towards the ground.
            let fine=textureSampleLevel(billows,periodic_filter,
                vec3(release.x,p.y+storm.origin.w,release.y)/2250.0,0.0);
            let grain=mix(veil.r,fine.r,0.65*fraction);
            rain*=1.0+(grain-0.52)*1.25/(1.0+fraction);
        }
        let sigma=0.009*cloud_mass+0.00067*rain;
        if sigma<=0.0 { continue; }
        let solar=mix(mix(low_sun,mid_sun,clamp((p.y-550.0)/3150.0,0.0,1.0)),
                      top_sun,clamp((p.y-3700.0)/7600.0,0.0,1.0));
        let direct=min(1.0,field.g/support);
        let sky_view=min(1.0,field.b/support);
        var beam_path=direct;
        var skylight=sky_view;
        var bounce=min(1.0,field.a/max(1e-6,field.r));
        if !coarse && cloud_mass>0.001 && ice<0.999 {
            // The broad calculation already includes the local column.
            // Replace its optical thickness by the directed neighbour's
            // value. This ratio is one in a homogeneous medium.
            let sigma=0.009*(1.0-ice);
            // Estimate unresolved diffuse attenuation about the mean of
            // the filtered path density and the local water sample.
            let broad=0.5*(smoothstep(0.072,0.73,field.r)+cloud_mass);
            if direct>0.01 {
                let toward=neighbor_mass(flow,uvw,storm.sun.xyz*150.0,field.r,detail,large.r,lod);
                let delta=190.0*sigma*(toward-cloud_mass);
                beam_path=min(1.0,direct*exp(-0.15*delta));
            }
            let up=neighbor_mass(flow,uvw,vec3(0.0,117.5,0.0),field.r,detail,large.r,lod);
            let down=neighbor_mass(flow,uvw,vec3(0.0,-84.0,0.0),field.r,detail,large.r,lod);
            let top=0.67*235.0*sigma;
            let bottom=0.67*168.0*sigma;
            skylight=min(1.0,sky_view*exp(top*(broad-up)));
            bounce=min(1.0,bounce*exp(bottom*(broad-down)));
        }
        let beam=pow(beam_path,6.66667);
        let scattered=secondary*pow(beam_path,2.8)+diffuse*beam_path+0.014*sqrt(beam_path);
        let lit_cloud=solar*(beam*phase+scattered)
                    +ambient*(0.038+0.77*skylight*sqrt(skylight)+0.035*altitude)
                    +lower*(backscatter*bounce);
        let lit_rain=ambient*(0.18+0.55*sky_view)+solar*phase*direct*0.42;
        let source=mix(lit_cloud,lit_rain,clamp(0.00067*rain/sigma,0.0,1.0));
        let opacity=1.0-exp(-sigma*min(advance,end-distance+advance));
        let removed=total.transmission*opacity;
        total.light+=removed*source;
        total.transmission*=1.0-opacity;
        weight+=removed*at;
        total.thermal+=select(0.0,removed,thermal);
    }
    total.distance=weight/max(1e-8,1.0-total.transmission);
    return total;
}
