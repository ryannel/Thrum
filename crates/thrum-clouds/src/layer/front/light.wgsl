@group(0) @binding(0) var<uniform> storm: FrontParams;
@group(0) @binding(1) var bank: texture_3d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;
@group(0) @binding(3) var light_field: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(4) var shadow_field: texture_storage_2d<rgba16float, write>;

@group(0) @binding(5) var air_mass: texture_3d<f32>;
@group(0) @binding(6) var periodic_filter: sampler;
@group(0) @binding(7) var air_light: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(8) var ground_depth: texture_2d<f32>;

@group(0) @binding(9) var ice_heads: texture_2d<f32>;

fn ice_shadow(point:vec3<f32>, count:u32, before:f32) -> f32 {
    if storm.lag.z<=0.0 || storm.sun.y<=0.0 {return 0.0;}
    let clip=ice_interval(point,storm.sun.xyz,storm,storm.span.w+before);
    if clip.x>=clip.y {return 0.0;}
    let step=(clip.y-clip.x)/f32(count);
    let width=step*storm.sun.y/storm.upper.w;
    var weight=0.0;
    for(var i=0u;i<count;i++){
        let at=clip.x+(f32(i)+0.5)*step;
        let release=ice_origin(point+storm.sun.xyz*at,storm);
        weight+=ice_density(release,at-before,width,storm,ice_heads,periodic_filter);
    }
    return weight*step*storm.lag.z/storm.upper.w;
}

fn coarse_sigma(sample: vec3<f32>,height:f32) -> f32 {
    let amount = max(sample.r, sample.g*ICE_WEIGHT);
    let cloud=mixed_extinction(height,liquid_extinction(sample.r),ice_extinction(sample.g),storm.freezing.xyz,ICE_SIGMA/WATER_SIGMA).x;
    return WATER_SIGMA * cloud + sample.b * (1.0-amount) * RAIN_SIGMA;
}

// Both the deep and shallow source are water. In a shared cell use
// their union, once. Clear padding makes clamp outside the bank safe.
fn field_sigma(point:vec3<f32>)->f32{
    var values=vec3(0.0);
    if storm.minimum.w>0.0 {
        let cells=frontal_uv(point,storm);
        values=textureSampleLevel(bank,linear_clamp,cells,0.0).rgb;
    }
    let uv=air_uv(point,storm);
    if uv.y>0.0 && uv.y<1.0 {
        // A parabola a-b*x² loses b*f*(1-f) when interpolated
        // at fraction f. At a clipped edge the same tap also
        // blends clear space. Ease the correction to zero
        // below twice the loss, bounding it by the filtered
        // amount with a continuous first derivative.
        let thermal=textureSampleLevel(air_mass,periodic_filter,uv,0.0);
        let f=fract(uv*vec3<f32>(textureDimensions(air_mass))-0.5);
        let correction=dot(f*(1.0-f),thermal.yzw);
        let edge=saturate(0.5*thermal.x/max(1e-6,correction));
        let water=thermal.x+correction*edge*(2.0-edge);
        values.x=max(values.x,saturate(water));
    }
    return coarse_sigma(values,point.y);
}

// The opposite boundary sets the escape fraction on the lit face.
// Eight intervals reach 5 km at storm scale. The effect of extra
// thickness decreases as the inverse square of the optical span.
fn away_from_sun(point:vec3<f32>,ray:vec3<f32>)->f32{
    var distance=0.0;
    var step=SUN_STEP*path_scale(storm);
    var depth=0.0;
    for(var i=0u;i<8u && depth<42.0;i++){
        let p=point+ray*(distance+0.5*step);
        if p.y<0.0 {break;}
        depth+=field_sigma(p)*step;
        distance+=step;
        step*=1.33;
    }
    return depth;
}

// Total optical depth and the part in the first cached step.
fn towards_light(point: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    var first = 0.0;
    var depth = 0.0;
    var step = SUN_STEP*path_scale(storm);
    var distance = SUN_OFFSET*path_scale(storm);
    // A ray dipping below a cloud can meet the same deck again
    // beyond its tangent. The exposed part of a setting Sun has a
    // slope at least as high as that tangent. Preserve the short
    // steps near the sample. Limit vertical travel farther along,
    // where a single geometric step could skip the entire deck.
    let bend=ray_bend(ray,storm);
    let limit=select(13u,40u,bend>0.0);
    var direction=ray;
    if bend>0.0 {
        direction.y=max(ray.y,-sqrt(max(0.0,4.0*bend*point.y)));
    }
    for (var i=0u;i<limit && depth<320.0;i++) {
        var span=step;
        if bend>0.0 {
            let slope=abs(direction.y+2.0*bend*distance);
            let dh=0.08*storm.span.y;
            let angular=2.0*dh/(slope+sqrt(slope*slope+4.0*bend*dh));
            span=min(min(step,angular),storm.span.w-distance);
            if span<=0.0 {break;}
        }
        let p=along_ray(point,direction,distance+0.5*span,bend);
        if bend>0.0 && p.y>storm.minimum.y+storm.span.y && p.y>point.y {break;}
        // With no deep bank the rising ray cannot re-enter the layer.
        if storm.minimum.w==0.0 && ray.y>0.0 && (p.y-storm.air.z)*storm.air.w>1.0 {break;}
        depth += field_sigma(p)*span;
        if i==0u {first=depth;}
        distance += span;
        step *= 1.29;
    }
    return vec2(depth,first);
}

// A zenith column alone leaves every upward-facing obstruction at
// the same brightness under a thick deck. Sample the space between
// the rolls from four oblique directions as well. Diffuse transport
// decays more slowly than the unscattered beam.
fn sky_chord(point:vec3<f32>,direction:vec3<f32>,g:f32)->vec2<f32> {
    var path=0.0;
    var stride=SKY_STEP*path_scale(storm);
    var distance=0.0;
    // Depth is measured along the chord. The projection recovers
    // the same vertical column for every ray through a level slab.
    for(var i=0u;i<7u;i++){
        let p=point+direction*(distance+0.5*stride);
        if storm.minimum.w==0.0 && (p.y-storm.air.z)*storm.air.w>1.0 {
            break;
        }
        path+=stride*field_sigma(p);
        distance+=stride;
        stride*=1.53;
    }
    // Average effective optical depth (-log transmission) over
    // projected area. Keep the vertical extinction for the Sun.
    let projected=path*direction.y;
    return vec2(2.0*direction.y*log2(resistance(projected,g)),path);
}

fn open_sky(point:vec3<f32>,direction:vec3<f32>,g:f32)->f32 {
    return sky_chord(point,direction,g).x;
}

fn sky_access(point:vec3<f32>,g:f32)->vec2<f32> {
    let up=sky_chord(point,vec3(0.0,1.0,0.0),g);
    // Integrate over elevation cosine with the zenith fixed. For two
    // Gauss-Radau nodes the interior ring is at 1/3. With three nodes
    // two staggered rings also see sideways under a deep overhang.
    let full=storm.detail.w>2.0;
    let h=select(0.33333333,0.15505103,full);
    let r=sqrt(1.0-h*h);
    let low=open_sky(point,vec3( r,h,0.0),g)
           +open_sky(point,vec3(-r,h,0.0),g)
           +open_sky(point,vec3(0.0,h, r),g)
           +open_sky(point,vec3(0.0,h,-r),g);
    if !full {return vec2(exp2(0.25*up.x+0.1875*low),up.y);}
    let c=0.64494897;
    let a=sqrt(0.5*(1.0-c*c));
    let high=open_sky(point,vec3( a,c, a),g)
            +open_sky(point,vec3(-a,c,-a),g)
            +open_sky(point,vec3( a,c,-a),g)
            +open_sky(point,vec3(-a,c, a),g);
    return vec2(exp2(up.x/9.0+low*0.09410077+high*0.12812146),up.y);
}

// Each lobe looks at a different patch of the ground, through the
// billows immediately below the sample. The receiver already has Sun
// optical depth. Broaden its transmission for a diffuse return and
// approach the local sky estimate beyond the finite shadow map.
fn reflected_lobe(point:vec3<f32>, side:vec2<f32>, sky:f32,g:f32)->vec2<f32> {
    let direction=vec3(side.x,-1.0,side.y);
    let path=max(0.0,point.y)*length(direction);
    let down=normalize(direction);
    var depth=0.0;
    var distance=0.0;
    var step=GROUND_STEP*path_scale(storm);
    for(var i=0u;i<5u && distance<path && depth<160.0;i++){
        let span=min(step,path-distance);
        let p=point+down*(distance+0.5*span);
        if storm.minimum.w==0.0 && p.y<storm.air.z {break;}
        depth+=field_sigma(p)*span;
        distance+=span;
        step*=1.87;
    }
    let footprint=point.xz+side*point.y;
    var edge=0.0;
    var tau=0.0;
    if storm.levels.x<=0.0 {
        let local=footprint-section_centre().xz;
        let section=deck_section();
        let ray=cloud_project(section,vec3(local.x,0.0,local.y));
        edge=max(abs(ray.x-0.5),abs(ray.y-0.5));
        let uv=cloud_uv(section,saturate(ray.xy));
        let sample=textureSampleLevel(ground_depth,linear_clamp,uv,0.0);
        if storm.levels.x<0.0 {
            tau=cloud_remaining(sample.rgb,ray.z)+sample.a;
        } else {
            tau=cloud_layer(sample,ray.z);
        }
    } else {
        let n=storm.direction.xy;
        let world=storm.origin.xz+vec2(n.y,-n.x)*footprint.x+n*footprint.y;
        let uv=(world-storm.receiver.xy)/storm.receiver.z;
        edge=max(abs(uv.x-0.5),abs(uv.y-0.5));
        tau=textureSampleLevel(ground_depth,linear_clamp,uv,0.0).r;
    }
    let reflected=mix(1.0/(1.0+GROUND_SHADOW*tau),sky,smoothstep(0.40,0.5,edge));
    return vec2(log2(resistance(depth*(-down.y),g)),reflected);
}

fn ground_access(point:vec3<f32>,sky:f32,g:f32)->vec2<f32> {
    if storm.detail.w==1.0 {return reflected_lobe(point,vec2(0.0),sky,g);}
    let diagonal=reflected_lobe(point,vec2(1.0,1.0),sky,g)
                +reflected_lobe(point,vec2(-1.0,-1.0),sky,g);
    if storm.detail.w==2.0 {return 0.5*diagonal;}
    return 0.25*(diagonal+reflected_lobe(point,vec2(1.0,-1.0),sky,g)
                         +reflected_lobe(point,vec2(-1.0,1.0),sky,g));
}

fn light_cell(id:vec3<u32>, solve:bool)->FluxCell {
    let size=textureDimensions(light_field);
    let shallow=id.z>=size.z;
    var at=id;
    var c=vec3(0.0);
    var point=vec3(0.0);
    if shallow {
        let other=textureDimensions(air_mass);
        at=air_id(id,size,other);
        if at.z>=other.z {return FluxCell();}
        c.x=textureLoad(air_mass,at,0).r;
        // The density tiles. The incident light also sees the finite
        // storm at this world position in the nearest period.
        let local=air_point((vec3<f32>(at)+0.5)/vec3<f32>(other),storm);
        let xz=local.xz-storm.air.xy;
        let here=xz+storm.overturn.x*round((storm.lift.xy-xz)/storm.overturn.x);
        point=vec3(here.x,local.y,here.y);
    } else {
        c=textureLoad(bank,id,0).rgb;
        let uv=(vec3<f32>(id)+0.5)/vec3<f32>(size);
        point=frontal_point(uv,storm);
    }
    let water=max(c.x,ICE_WEIGHT*c.y);
    var beam=1.0;
    var access=1.0;
    // The volumes can overlap at cloud base. Rain fills the remaining
    // fraction, keeping the mass and both weighted paths in unorm range.
    let rain=c.z*(1.0-water);
    let mass=water+rain;
    var diffuse=0.0;
    var state=0u;
    var crystals=0.0;
    var reflected=0.0;
    if mass>0.0 {
        let path=towards_light(point,storm.sun.xyz);
        let tau=path.x;
        var high=0.0;
        if tau<42.0 {high=ice_shadow(point,3u,0.0);}
        beam=pack_beam(tau+high,path.y,resolve_sun(storm));
        let medium=mixed_extinction(point.y,liquid_extinction(c.x),ice_extinction(c.y),storm.freezing.xyz,ICE_SIGMA/WATER_SIGMA);
        let g=mix(WATER_G,ICE_G,medium.y);
        let sky=sky_access(point,g);
        access=1.0/sky.x;
        if water>0.0 {
            let down=ground_access(point,access,g);
            // The view and sky cube share a centre. A finite storm
            // cell has the same direction in both. Leave the angular
            // part of periodic and stratified layers to the ray.
            var mu=0.0;
            if !shallow && storm.overturn.z<1.0 {
                let eye=vec3(storm.lift.x,storm.occupied[1].w,storm.lift.y);
                let delta=point-eye;
                mu=delta.y*inverseSqrt(max(1.0,dot(delta,delta)));
            }
            access=sky_response(sky.x,exp2(down.x),g,mu);
            reflected=water*down.y;
        }
        if water>0.0 && storm.sun.y> -0.10 {
            let local=WATER_SIGMA*medium.x*SUN_OFFSET*path_scale(storm);
            let toward=tau+high+local;
            let away=away_from_sun(point,-storm.sun.xyz);
            let h=max(storm.sun.y,0.0);
            let interior=all(id>vec3(0u)) && all(id+vec3(1u)<size);
            if solve && !shallow && medium.x>0.0 && interior {
                state=initial_light(toward,away,sky.y,h,g,medium.x);
                crystals=medium.y;
            }else{
                diffuse=solar_diffuse(toward,away,sky.y,h,storm.overturn.z<1.0,g);
            }
        }
    }
    // Filter the light weighted by the local mass. Clear neighbours must
    // not leak sunlight into a deeply shadowed base or a rain shaft.
    let span=solar_span(storm.sun.y,storm.overturn.z>=1.0);
    let solar=store_diffuse(diffuse,water,span,at);
    let result=vec4(solar,beam*mass,access*mass,reflected);
    if shallow {
        textureStore(air_light,at,result);
    }else if solve {
        // Red is still free in the active cells. Keep the ice
        // fraction here until the final directional evaluation.
        let data=vec4(select(solar,crystals,state!=0u),result.yzw);
        return FluxCell(pack4x8unorm(data),state);
    }else{
        textureStore(light_field,at,result);
    }
    return FluxCell();
}

@compute @workgroup_size(8,4,4)
fn illuminate(@builtin(global_invocation_id) id:vec3<u32>) {
    _=light_cell(id,false);
}

@compute @workgroup_size(8,8)
fn shadow(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=textureDimensions(shadow_field);
    if any(id.xy>=size) {return;}
    if storm.levels.x<=0.0 {
        let uv=(vec2<f32>(id.xy)+0.5)/vec2<f32>(size);
        textureStore(shadow_field,id.xy,section_shadow(uv));
        return;
    }
    let xz=storm.receiver.xy+(vec2<f32>(id.xy)+0.5)*(storm.receiver.z/vec2<f32>(size));
    let origin=frontal_position(vec3(xz.x,storm.receiver.w,xz.y),storm);
    // For a dipping ray h(t)=s*t+b*t², rebase at the sunward
    // datum crossing t=-s/b. The rise there starts at slope -s.
    // The true Sun and the planet's shadow still come from the air.
    var ray=storm.sun.xyz;
    if storm.overturn.w>0.0 {ray.y=abs(ray.y);}
    let bounds=intervals(origin,ray,storm,storm.span.w);
    // Four receivers, one ray. March towards the surface so an
    // opaque bank below a high receiver cannot terminate its path.
    let starts=vec4(0.0,storm.levels.xyz);
    var tau=vec4(0.0);
    if bounds.y>bounds.x && storm.sun.w>0.0 {
        let gap=max(0.0,bounds.w-bounds.z);
        let step=(bounds.y-bounds.x-gap)/40.0;
        let bend=ray_bend(ray,storm);
        for(var i=0u;i<40u && tau.x<12.0;i++) {
            let at=bounds.y-gap-(f32(i)+0.5)*step;
            let distance=select(at,at+gap,at>=bounds.z);
            let position=along_ray(origin,ray,distance,bend);
            let rise=max(1e-5,step*(ray.y+2.0*bend*distance));
            let covered=saturate(vec4(0.5)+(vec4(position.y)-starts)/rise);
            tau+=field_sigma(position)*step*covered;
        }
    }
    if storm.lag.z>0.0 {
        let fraction=saturate((vec4(storm.upper.z)-starts)/max(1.0,storm.upper.w));
        // A slant path can cross many release cells in a sheared
        // layer. Resolve it once per shadow texel, outside the two
        // lighting volumes. Keep the count fixed as the Sun moves.
        let count=4u+2u*u32(storm.detail.w);
        tau+=fraction*ice_shadow(origin,count,0.0);
    }
    textureStore(shadow_field,id.xy,tau*storm.sun.w);
}
