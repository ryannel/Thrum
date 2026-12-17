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

@group(2) @binding(10) var ice_heads: texture_2d<f32>;

struct Passage {
    light: vec3<f32>,
    transmission: f32,
    distance: f32,
    thermal: f32,
    ice: f32,
}

fn sample_bank(p:vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(lit,field_filter,frontal_uv(p,storm),0.0);
}

// Approximate the last scatter as a separate layer. Replace just
// that layer's 1/(1+k*tau) factor. A reciprocal over the whole path
// would suppress variation near the viewer as the far column thickens.
fn diffuse_path(t:f32, coefficient:f32, coarse:f32, resolved:f32)->f32{
    return min(1.0,t*(1.0+coefficient*coarse)/(1.0+coefficient*resolved));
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

// Bound the largest possible density increase. The filtered billows
// are unorm. For t in [0,1] the detail ramp t*t*(3-2*t) <= 3*t*t.
// A future change to either ramp must keep the skipped interval clear.
const EDGE_GAIN=1.15f;
const EDGE_START=0.01f;
const EDGE_END=0.34f;
const BILLOW_BIAS=0.51f;
const CLEAR_LIMIT=0.06f;
const CLEAR_T=(CLEAR_LIMIT-EDGE_START)/(EDGE_END-EDGE_START);
const_assert EDGE_START<CLEAR_LIMIT && CLEAR_LIMIT<EDGE_END;
const_assert CLEAR_LIMIT+EDGE_GAIN*3.0*CLEAR_T*CLEAR_T*(1.0-BILLOW_BIAS)<LIQUID_EDGE;

fn cloud_density(amount:f32, variation:f32, detail:f32)->f32{
    return liquid_extinction(amount+detail*(variation-BILLOW_BIAS));
}

fn liquid_variation(large:f32, small:vec4<f32>)->f32{
    return 0.63*large+0.27*small.r+0.10*small.g;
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

// A lifted field can extend over the horizon. Bound its filtered
// density before marching. For a descending ray that can turn upwards
// again, keep the full interval.
fn bank_interval(origin:vec3<f32>,ray:vec3<f32>,bend:f32,end:f32)->vec2<f32>{
    var lo=storm.occupied[0].xyz;
    var hi=storm.occupied[1].xyz;
    if storm.deck.w>0.0 {
        if hi.y<lo.y {return vec2(end,0.0);}
        let cell=storm.span.y/f32(textureDimensions(lit,0).y);
        lo.y-=cell;
        hi.y+=cell;
        if bend>0.0 {
            if ray.y<0.0 {return vec2(0.0,end);}
            let h=max(vec2(0.0),vec2(lo.y,hi.y)-origin.y);
            let d=2.0*h/max(vec2(1e-8),ray.y+sqrt(ray.y*ray.y+4.0*bend*h));
            return vec2(d.x,min(d.y,end));
        }
    }
    return box_interval(origin,ray,lo,hi,end);
}

// Leave each occupied sample on its original step. Cropping a ray
// directly to a moving cloud base would shift the sampling of all
// later clouds whenever the height of a distant cell changed.
fn clear_steps(first:f32,start:f32,step:f32,initial:f32,slope:f32,angular:f32)->f32{
    let span=min((step-initial)/slope,step/angular-start);
    return floor(max(0.0,min(first-start,span))/step)*step;
}

fn storm_trace(camera:vec3<f32>, direction:vec3<f32>, limit:f32, offset:f32, coarse:bool) -> Passage {
    let origin=frontal_position(camera,storm);
    let ray=frontal_direction(direction,storm);
    let bounds=intervals(origin,ray,storm,storm.span.w);
    let bend=ray_bend(ray,storm);
    let end=min(limit,bounds.y);
    var total=Passage(vec3(0.0),1.0,0.0,0.0,0.0);
    if end<=bounds.x {return total;}
    let bank=bank_interval(origin,ray,bend,end);
    let valid=storm.minimum.w>0.0 && bank.x<bank.y;
    // Skip the empty tail whenever only the shallow layer remains.
    let air_span=air_segment(origin,ray,storm,end);
    let stop=max(select(0.0,bank.y,valid),select(0.0,air_span.y,air_span.x<air_span.y));
    if stop<=bounds.x {return total;}
    let mu=clamp(dot(storm.sun.xyz,ray),-1.0,1.0);
    // Scattering orders broaden and photons find shorter paths as
    // directionality is lost. Evaluate each normalised phase once per ray.
    // Two lobes with a shortwave mean cosine of 0.8505. Use the
    // third and eighth powers of that moment for broader orders.
    let cosine=0.955*0.90+0.045*(-0.20);
    let phase=0.955*phase_hg(0.90,mu)+0.045*phase_hg(-0.20,mu);
    let secondary=0.74*phase_hg(0.615,mu);
    let diffuse=0.48*phase_hg(0.274,mu);
    // Bulk ice uses the full asymmetry here. The anvil shares its
    // unscaled beam and optical depth with the lighting volume.
    let ice_phase=vec3(phase_hg(0.75,mu),0.74*phase_hg(0.422,mu),0.48*phase_hg(0.10,mu));
    let ambient=sky_incident();
    // The lower hemisphere of the atmosphere lookup already includes
    // the illuminated ground. The outgoing light lobe favours the sky
    // above for a viewer below the cloud.
    let lower=environment_clear_sky_radiance(vec3(0.0,-1.0,0.0));
    let backscatter=0.5-0.25*ray.y;
    let rain_sky=mix(ambient,lower,backscatter);
    let datum=vec3(camera.x,storm.origin.y,camera.z);
    // Near sunrise the upper part of a low cloud can already be in
    // daylight while fog at the shore is still in the Earth's shadow.
    let low_height=select(550.0,min(550.0,0.5*storm.deck.w),storm.deck.w>0.0);
    let low_sun=environment_cloud_sun(datum+vec3(0.0,low_height,0.0));
    let mid_sun=environment_cloud_sun(datum+vec3(0.0,3700.0,0.0));
    let top_sun=environment_cloud_sun(datum+vec3(0.0,11300.0,0.0));
    let scale=path_scale(storm);
    let base_step=select(storm.direction.z,storm.direction.w,coarse)*scale;
    let step_limit=select(252u,88u,coarse);
    // The sky behind this layer includes bright point sources. A
    // residual of 1/1000 leaves them visible through a dense deck.
    // The coarser lighting cube sees diffuse sky without stars.
    let background=select(1.0e-6,0.001,coarse);
    let cutoff=select(background,1.0e-8,mu>0.996);
    // Even the longest visible interval must fit the sample budget.
    // The lower bound grows geometrically. Spend small steps on nearby
    // structure and allow the far cells to cover a longer path.
    let slope=select(0.009,0.022,coarse);
    let initial=(end-bounds.x)*slope/(pow(1.0+slope,f32(step_limit))-1.0);
    let width_per_metre=select(1.0/f32(max(1u,cloud.active_extent.y)),0.022,coarse);
    let texels_per_metre=f32(textureDimensions(billows,0).x)/vec2(7600.0,3120.0);
    let first=min(select(end,bank.x,valid),select(end,air_span.x,air_span.x<air_span.y));
    let angular=select(0.0048,0.022,coarse);
    var distance=bounds.x+clear_steps(first,bounds.x,base_step,initial,slope,angular);
    var weight=0.0;
    for (var i=0u;i<step_limit && distance<min(stop,end) && total.transmission>cutoff;i++) {
        if distance>=bounds.z && distance<bounds.w {
            distance=bounds.w;
            if distance>=end {break;}
        }
        // A continuous step avoids visible layer boundaries as the
        // advancing cloud base crosses an integration interval.
        let stride=max(base_step, distance*angular);
        let required=initial+slope*(distance-bounds.x);
        // Absorb any accumulated floating point error on the last tap.
        let span=select(min(max(stride,required),end-distance),end-distance,i+1u==step_limit);
        // Resolve rings in nearby high-contrast billows. As the ray
        // footprint widens, return continuously to the midpoint.
        let at=distance+span*mix(offset,0.5,smoothstep(1500.0,4200.0,distance));
        let p=along_ray(origin,ray,at,bend);
        // Keep the original stepping phase across clear prefixes. The
        // dynamic bound can change abruptly when a new cell appears.
        var field=vec4(0.0);
        if valid && at>=bank.x && at<=bank.y {field=sample_bank(p);}
        // Reconstruct water and rain separately only where they can
        // overlap. This retains four channels per cached lighting cell.
        var rain=0.0;
        if field.r>0.0 && p.y<storm.lift.w && storm.overturn.z<=1.0 {
            rain=min(field.r,textureSampleLevel(phases,field_filter,frontal_uv(p,storm),0.0).a);
            field.r-=rain;
        }
        let air=air_uv(p,storm);
        var thermal=false;
        if air.y>0.0 && air.y<1.0 {
            let fade=1.0-smoothstep(0.70*storm.span.w,storm.span.w,at);
            let other=textureSampleLevel(air_light,periodic_filter,air,0.0)*fade;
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
        // A clear point says nothing about the next interval.
        // Keep the stride through a thin, nearly horizontal edge.
        distance+=span;
        if support<0.0005 {continue;}
        let solar=mix(mix(low_sun,mid_sun,clamp((p.y-low_height)/(3700.0-low_height),0.0,1.0)),
                      top_sun,clamp((p.y-3700.0)/7600.0,0.0,1.0));
        let direct=min(1.0,field.g/support);
        let sky_view=min(1.0,field.b/support);
        var cloud_mass=0.0;
        var ice=0.0;
        var lit_cloud=vec3(0.0);
        // Skip the liquid work in clear and rain-only samples.
        // Never cull thin ice or change the rain step.
        let can_freeze=!thermal && p.y>storm.phases.w && field.r>0.0;
        if field.r>CLEAR_LIMIT || can_freeze {
            let altitude=clamp(p.y/10500.0,0.0,1.0);
            let eddy=vec3(p.x+storm.air.x,p.y-storm.lift.z,p.z+storm.air.y);
            var flow=select(advect_billows(p,storm),eddy,thermal)/scale;
            if storm.overturn.z>1.0 && !thermal {
                // The ridge stores the flow coordinate weighted
                // by liquid to keep dry neighbours from pulling
                // the pattern away from a thinning edge.
                let v=textureSampleLevel(phases,field_filter,frontal_uv(p,storm),0.0).a;
                let strand=2.0*storm.overturn.z*v/field.r-1.0;
                flow.y=strand*storm.deck.w/scale;
            }
            // A trilinear tap covers two texels per axis. Match the variance
            // of a box-filtered mip plus linear interpolation to the length
            // of the integration segment and the pixel width in the other axes.
            let width=at*width_per_metre;
            let footprint=sqrt(span*span+2.0*width*width)/(3.0*scale);
            let lod=max(vec2(0.0),log2(footprint*texels_per_metre));
            let large=textureSampleLevel(billows,periodic_filter,flow/7600.0,lod.x);
            let uvw=flow+vec3(470.0,290.0,470.0)*(large.agb-0.5);
            let small=textureSampleLevel(billows,periodic_filter,uvw/3120.0,lod.y);
            let breakup=liquid_variation(large.r,small);
            var liquid=field.r;
            var frozen=0.0;
            if can_freeze {
                // Liquid towers can protrude through the spreading ice.
                let parts=textureSampleLevel(phases,field_filter,frontal_uv(p,storm),0.0);
                liquid=min(liquid,parts.r);
                if parts.g>0.0 {
                    let extent=length(ice_axes(ray,storm.outflow.xy))*span;
                    let coverage=sqrt(extent*extent+2.0*width*width)/3.0;
                    let level=max(0.0,log2(coverage*texels_per_metre.y*(3120.0/ICE_PERIOD)));
                    let strand=textureSampleLevel(billows,periodic_filter,ice_coordinates(p,storm)/ICE_PERIOD,level);
                    // The middle octave is 195 m across. Strain follows
                    // the travel across the layer. The vertical scale
                    // spans the depth of a typical aging sheet.
                    let trail=smoothstep(0.20,0.80,mix(strand.r,strand.g,0.8));
                    frozen=ice_extinction(parts.g)*2.0*trail;
                }
            }
            let detail=(EDGE_GAIN-0.61*smoothstep(0.40,0.80,liquid))
                      *smoothstep(EDGE_START,EDGE_END,liquid)*select(storm.overturn.y,1.0,thermal);
            let water_mass=cloud_density(liquid,breakup,detail);
            cloud_mass=max(water_mass,frozen);
            ice=frozen/max(1e-6,cloud_mass);
            var beam_path=direct;
            var skylight=sky_view;
            var bounce=min(1.0,field.a/max(1e-6,field.r));
            if !coarse && cloud_mass>0.001 && ice<0.999 {
                // The broad calculation already includes the local column.
                // Replace its optical thickness by the directed neighbour's
                // value. This ratio is one in a homogeneous medium.
                let sigma=WATER_SIGMA*(1.0-ice)*scale;
                // Estimate unresolved diffuse attenuation about the mean of
                // the filtered path density and the local water sample.
                let broad=0.5*(liquid_extinction(liquid)+water_mass);
                if direct>0.01 {
                    let toward=neighbor_mass(flow,uvw,storm.sun.xyz*(SUN_OFFSET+0.5*SUN_STEP),liquid,detail,large.r,lod);
                    let delta=SUN_STEP*sigma*(toward-broad);
                    beam_path=min(1.0,direct*exp(-BEAM_RATE*delta));
                }
                let up=neighbor_mass(flow,uvw,vec3(0.0,0.5*SKY_STEP,0.0),liquid,detail,large.r,lod);
                let down=neighbor_mass(flow,uvw,vec3(0.0,-0.5*GROUND_STEP,0.0),liquid,detail,large.r,lod);
                // The sky stores a blend of short and long paths.
                // Match its first derivative at zero optical depth.
                let sky_rate=SKY_LONG_WEIGHT*DIFFUSE_LONG+(1.0-SKY_LONG_WEIGHT)*DIFFUSE_SHORT;
                skylight=diffuse_path(sky_view,sky_rate*SKY_STEP*sigma,broad,up);
                bounce=diffuse_path(bounce,DIFFUSE_SHORT*GROUND_STEP*sigma,broad,down);
            }
            // Fill the interval before the cached Sun path with
            // the local extinction. It affects every scattering order.
            beam_path*=exp(-BEAM_RATE*WATER_SIGMA*SUN_OFFSET*scale*cloud_mass);
            let beam=pow(beam_path,1.0/BEAM_RATE);
            // The third-order lobe needs two earlier collisions.
            // Approximate that probability on a short uniform chord.
            // Near-forward events deflect little. For the diffuse tail
            // use the probability of losing directional memory instead.
            // The collision probability must tend to zero in thin
            // ice too. Use extinction on the chord for either phase.
            let tau=WATER_SIGMA*340.0*scale*mix(0.5*(liquid+water_mass),frozen,ice);
            let g=mix(cosine,0.75,ice);
            let response=mix(vec3(phase,secondary,diffuse),ice_phase,ice);
            let twice=1.0-(1.0+tau)*exp(-tau);
            let retention=1.0-exp(-(1.0-g)*tau);
            let scattered=twice*response.y*pow(beam_path,3.8)
                         +retention*response.z*beam_path+0.014*sqrt(beam_path);
            lit_cloud=solar*(beam*response.x+scattered)
                        +ambient*((0.48+0.34*retention)*skylight+0.035*altitude)
                        +lower*(backscatter*bounce);
        }
        if rain>0.001 {
            // Follow the same sloping characteristic as the deposited
            // shaft. At every height recover the point of release.
            let fraction=clamp(1.0-p.y*storm.phases.z,0.0,1.0);
            let release=p.xz-storm.phases.xy*fraction-storm.deck.xy;
            let veil=textureSampleLevel(billows,periodic_filter,
                vec3(release.x,(p.y+storm.origin.w)*0.18,release.y)/6400.0,0.0);
            // The volume supplies the coherent shaft. Mix out release-point
            // variations as the drop travels towards the ground.
            let fine=textureSampleLevel(billows,periodic_filter,
                vec3(release.x,p.y+storm.origin.w,release.y)/2250.0,0.0);
            let grain=mix(veil.r,fine.r,0.65*fraction);
            rain*=1.0+(grain-0.52)*1.25/(1.0+fraction);
        }
        // The player sees individual drops over part of the near
        // segment. The sky cube retains the whole continuous path.
        if !coarse && cloud.weather[0].z>0.0 && i==0u && bounds.x<FAR_FADE.y {
            let replaced=resolved_length(bounds.x+span)-resolved_length(bounds.x);
            rain*=max(0.0,1.0-replaced/span);
        }
        let sigma=WATER_SIGMA*cloud_mass+RAIN_SIGMA*rain;
        if sigma<=0.0 { continue; }
        // The shaft shares the cloud's diffuse openings. The local
        // droplet probes apply only to cloud water.
        let lit_rain=rain_sky*sky_view+solar*phase*direct*0.42;
        let rain_share=clamp(RAIN_SIGMA*rain/sigma,0.0,1.0);
        let source=mix(lit_cloud,lit_rain,rain_share);
        let opacity=1.0-exp(-sigma*span);
        let removed=total.transmission*opacity;
        total.light+=removed*source;
        total.transmission*=1.0-opacity;
        weight+=removed*at;
        total.thermal+=select(0.0,removed,thermal);
        // The anvil continues with the air at the cap when the line
        // runs ahead of it. Only its removed light follows that motion.
        total.ice+=removed*(1.0-rain_share)*ice;
    }
    total.distance=weight/max(1e-8,1.0-total.transmission);
    return total;
}

// The incident and the outgoing ray cross the same slab. Integrate
// exp(-x*view_depth - (1-x)*sun_depth) from one face to the other.
// Seen from above the two paths instead start at the same face.
// Divide by the fraction removed on the view path to recover the
// mean source. The shallow-angle limit is continuous at equal depths.
fn slab_beam(view_depth:f32,sun_depth:f32,below:bool)->f32{
    let gap=select(view_depth+sun_depth,abs(view_depth-sun_depth),below);
    let floor=select(0.0,min(view_depth,sun_depth),below);
    let small=1.0-0.5*gap;
    let chord=select((1.0-exp(-gap))/max(1.0e-5,gap),small,gap<0.001);
    let path=select(view_depth/max(1e-5,1.0-exp(-view_depth)),1.0+0.5*view_depth,view_depth<0.001);
    return exp(-floor)*chord*path;
}

// Sheet of fall streaks. The coarse source evolves on the CPU. Short
// waves along the characteristic are filtered out as the footprint grows.
fn ice_trace(camera:vec3<f32>, direction:vec3<f32>, limit:f32, coarse:bool, bank:Passage)->Passage{
    if storm.lag.z<=0.0 {return bank;}
    let origin=frontal_position(camera,storm);
    let ray=frontal_direction(direction,storm);
    let clip=ice_interval(origin,ray,storm,min(limit,storm.span.w));
    if clip.x>=clip.y || (bank.transmission<=0.0001 && clip.x>bank.distance) {return bank;}
    let count=select(3u+u32(storm.detail.w),4u,coarse);
    let step=(clip.y-clip.x)/f32(count);
    let step_h=step*length(ray.xz);
    let fraction=step*abs(ray.y)/storm.upper.w;
    let radius=length(storm.lag.xy);
    let axis=storm.lag.xy/max(1.0,radius);
    let stretch=radius/(radius+910.0);
    let width=select(clip.y/f32(max(1u,cloud.active_extent.y)),0.022*clip.y,coarse);
    let mip=max(0.0,log2(max(1.0,width)*f32(textureDimensions(billows,0).x)/6200.0));
    var total=0.0;
    var moment=0.0;
    for(var i=0u;i<count;i++){
        let distance=clip.x+(f32(i)+0.5)*step;
        let source=ice_origin(origin+ray*distance,storm);
        let wet=ice_density(source,distance,fraction,storm,ice_heads,periodic_filter);
        if wet<=0.0 {continue;}
        // The fall streak bends across the shear. Use the broad
        // eight-cell octave for this displacement, the twenty-cell
        // octave for small changes along the trail. The Worley ramp
        // spans 0.68 cell. Keep the two displacement gradients below
        // one in combination even after bilinear interpolation.
        let swirl=textureSampleLevel(billows,periodic_filter,vec3(source.xy/35000.0,0.055*source.z),0.0);
        let cells=35000.0/vec2(8.0,20.0);
        let curl=(swirl.ag-0.5)*cells*(0.68*vec2(0.52,0.24));
        let drift=source.xy+vec2(-axis.y,axis.x)*curl.x+axis*curl.y;
        let filament=drift-axis*dot(drift,axis)*stretch;
        let fine=textureSampleLevel(billows,periodic_filter,vec3(filament/4450.0,0.08*source.z),mip);
        var clumps=smoothstep(0.28,0.83,0.63*swirl.r+0.37*fine.r);
        if storm.plume.w>0.0 {
            // Small convection within a thin cold layer. The energy
            // bearing rolls scale with depth, and the fall streak still
            // follows the integrated shear. Filter below one sample.
            let cell=storm.upper.w*1.6;
            // The broad lifting regions bend the short waves. Reuse
            // the two displacements of the fall streaks at their own
            // scales so successive groups do not repeat on a lattice.
            // An axis-aligned slice repeats every eight cells in
            // both directions. Use an isometric section whose normal
            // has incommensurate components. Keep the third coordinate
            // along the fall, so all grains still share the upper wind.
            let turn=source.xy+0.75*curl.yx+0.2*(fine.ag-0.5)*cell;
            let up=vec3(1.0,sqrt(2.0),sqrt(3.0))/sqrt(6.0);
            let across=vec3(sqrt(2.0),-1.0,0.0)/sqrt(3.0);
            let uv=mat3x3(across,cross(up,across),up)*vec3(turn/(8.0*cell),0.041*source.z);
            let level=max(0.0,log2(max(1.0,width)*f32(textureDimensions(billows,0).x)/(8.0*cell)));
            let head=textureSampleLevel(billows,periodic_filter,uv,level);
            let crest=smoothstep(0.45,0.72,0.62*head.a+0.38*head.r);
            let visible=1.0-smoothstep(0.3,1.2,width/cell);
            clumps=mix(clumps,2.1*crest,visible*storm.plume.w);
        }
        let contribution=wet*mix(2.0*clumps,1.0,smoothstep(1200.0,4000.0,step_h));
        total+=contribution;
        moment+=distance*contribution;
    }
    if total<=0.0 {return bank;}
    let distance=moment/total;
    // Resolve the broad part of the ice phase. Geometric diffraction
    // puts half the energy into a very narrow forward lobe. Keep that
    // part on the view ray. The remaining lobes have mean cosine 0.5,
    // giving a total asymmetry of 0.75. Direct Sun queries still
    // report the full unscattered optical depth.
    let depth=0.5*total*step*storm.lag.z/storm.upper.w;
    let through=exp(-depth);
    let mu=clamp(dot(storm.sun.xyz,ray),-1.0,1.0);
    let phase=phase_hg(0.50,mu);
    let beam=slab_beam(depth,depth*abs(ray.y)/max(0.04,storm.sun.y),ray.y>=0.0);
    let direct=environment_cloud_sun(camera+direction*distance);
    let ice=direct*(beam*phase+0.009)+0.60*sky_incident();

    // Split the high layer around the bank's opacity-weighted
    // distance. Retain the same combined optical depth as they cross.
    let bank_scale=exp(-depth*clamp((bank.distance-clip.x)/(clip.y-clip.x),0.0,1.0));
    let weight=(1.0-bank_scale)+bank.transmission*(bank_scale-through);
    let transmitted=bank.transmission*through;
    let range=(bank_scale*(1.0-bank.transmission)*bank.distance+weight*distance)/max(1e-8,1.0-transmitted);
    return Passage(bank_scale*bank.light+weight*ice,transmitted,range,
                   bank_scale*bank.thermal,bank_scale*bank.ice+weight);
}

fn weather_trace(camera:vec3<f32>, direction:vec3<f32>, limit:f32, offset:f32, coarse:bool)->Passage{
    let bank=storm_trace(camera,direction,limit,offset,coarse);
    return ice_trace(camera,direction,limit,coarse,bank);
}
