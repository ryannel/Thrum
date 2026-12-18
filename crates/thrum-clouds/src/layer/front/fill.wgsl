@group(0) @binding(0) var<uniform> storm: FrontParams;
@group(0) @binding(1) var<storage, read> parcels: array<SourceParcel>;
@group(0) @binding(2) var<storage, read> bins: array<u32>;
@group(0) @binding(3) var coarse: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(4) var billows: texture_3d<f32>;
@group(0) @binding(5) var periodic_filter: sampler;

@group(0) @binding(6) var air_mass: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(7) var<storage, read> columns: array<vec4<f32>>;

// A vertical profile at each horizontal lattice point. The point
// query applies the same height law before horizontal interpolation.
fn lifted(profile: vec4<f32>, y:f32)->vec3<f32>{
    if profile.y<=profile.x || y>=profile.y { return vec3(0.0); }
    let h=(y-profile.x)/(profile.y-profile.x);
    let liquid=profile.z*smoothstep(0.0,1.0,5.0*h)*smoothstep(0.0,1.0,4.0*(1.0-h));
    let area=max(0.0,1.0-max(0.0,profile.x-y)*storm.deck.z);
    let rain=profile.w*area*sqrt(area)*smoothstep(0.0,1.0,1.0-6.0*h);
    return vec3(liquid,0.0,rain);
}

fn thermal(id:vec3<u32>,size:vec3<u32>){
    let grid=MIXED_GRID;
    let tile=id*grid/size;
    let i=BANK_TILES+tile.x+grid.x*(tile.y+grid.y*tile.z);
    let stop=bins[i+1u];
    let point=air_point((vec3<f32>(id)+0.5)/vec3<f32>(size),storm);
    var amount=0.0;
    var curvature=vec3(0.0);
    let extent=vec3(storm.overturn.x,1.0/max(1e-8,storm.air.w),storm.overturn.x)/vec3<f32>(size);
    for (var k=bins[i]; k<stop; k++){
        let p=parcels[bins[k]];
        let raw=point-p.centre.xyz;
        let delta=raw.xz-storm.overturn.x*round(raw.xz/storm.overturn.x);
        let v=vec3(delta.x,raw.y,delta.y)*p.inverse.xyz;
        let base=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
        let peak=p.composition.x*base;
        let here=peak*max(0.0,1.0-dot(v,v));
        if here>amount {
            let span=extent*p.inverse.xyz;
            curvature=peak*span*span;
            amount=here;
        }
    }
    // The strongest thermal supplies the quadratic coefficient
    // of each axis in voxel units. The view adds finer billows.
    textureStore(air_mass,id,vec4(amount,curvature));
}

// The continuous outflow of IceSpread::profile. Solve directly for
// the age of closest approach in units of the expanding anvil radius.
// No discrete samples of a long wind path appear in the silhouette.
fn anvil(p:SourceParcel,point:vec3<f32>)->f32{
    let q=(point-p.centre.xyz)*p.inverse.xyz;
    let axis=p.drift.xz*p.inverse.xz;
    let s=p.composition.w;
    let g=1.0-s;
    let a=dot(axis,axis);
    var t=1.0;
    if a>1e-12 {
        let k=clamp((2.0*s*dot(q.xz,axis)+g*dot(q.xz,q.xz))/a,0.0,1.0+s);
        t=k/(s+sqrt(s*s+g*k));
    }
    let d=q.xz-axis*t;
    let profile=max(0.0,1.0-q.y*q.y-dot(d,d)/(s+g*t));
    return p.composition.y*profile*(1.0-p.drift.w*t);
}

@compute @workgroup_size(8,4,4)
fn deposit(@builtin(global_invocation_id) id: vec3<u32>) {
    let size=textureDimensions(coarse);
    if id.z>=size.z {
        let small=textureDimensions(air_mass);
        let here=air_id(id,size,small);
        if here.z<small.z { thermal(here,small); }
        return;
    }
    let grid=size/FRONT_TILE;
    let tile=id/FRONT_TILE;
    let i=tile.x + grid.x*(tile.y+grid.y*tile.z);
    let stop=bins[i+1u];
    let point=frontal_point((vec3<f32>(id)+0.5)/vec3<f32>(size),storm);
    var mixture=vec3(0.0);
    var stream=0.0;
    if storm.deck.w>0.0 {
        let slot=id.x+size.x*id.z;
        var profile=columns[slot];
        mixture=lifted(profile,point.y);
        if storm.overturn.z>1.0 {
            // A ridge has no rain. Use the spare channel to
            // follow the air through a stationary wave. Encode
            // one interval per band and the signed height within it.
            var layer=0.0;
            for(var i=1u;i<u32(storm.overturn.z);i++){
                let row=columns[slot+i*size.x*size.z];
                let liquid=lifted(row,point.y);
                if liquid.x>mixture.x {
                    layer=f32(i);
                    profile=row;
                    mixture=liquid;
                }
            }
            let h=(point.y-0.5*(profile.x+profile.y))/storm.deck.w;
            stream=(layer+0.5+0.5*h)/storm.overturn.z;
        }
    }
    for (var k=bins[i]; k<stop && storm.deck.w==0.0; k++) {
        let entry=bins[k];
        let base=(entry>>FRONT_GROUP)*FRONT_GROUP;
        var bits=entry&((1u<<FRONT_GROUP)-1u);
        while bits!=0u {
            let p=parcels[base+firstTrailingBit(bits)];
            bits&=bits-1u;
            let floor_fade=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
            if p.composition.y>0.0 {
                mixture.y=max(mixture.y,anvil(p,point)*floor_fade);
                continue;
            }
            let centre=p.centre.xyz+p.drift.xyz*clamp(p.composition.w-point.y*p.drift.w,0.0,1.0);
            let v=(point-centre)*p.inverse.xyz;
            let profile=max(0.0,1.0-dot(v,v));
            var local=p.composition.xyz*(floor_fade*profile);
            if local.x>0.0 {
                // Transport the unresolved folds halfway between the rising
                // parcel and the air around it. Reflect in a diagonal plane
                // to decorrelate them from the fine billows on the view ray.
                let origin=0.5*(advect_billows(point,storm)+(point-centre));
                let offset=origin-vec3(dot(origin,vec3(2.0/3.0)));
                let cell=storm.span.xyz/vec3<f32>(size);
                let width=length(cell)*f32(textureDimensions(billows,0).x)/3.0;
                let lod=max(0.0,log2(width/8400.0));
                let gust=textureSampleLevel(billows,periodic_filter,offset/8400.0,lod);
                let rank=smoothstep(0.10,0.82,gust.r);
                local.x=p.composition.x*floor_fade*wet_profile(profile,rank);
            }
            mixture=max(mixture,local);
        }
    }
    // A continuous deck gets its variation here. Storms already
    // mixed their moist air before combining the individual parcels.
    if mixture.x>0.0 && storm.deck.w>0.0 && storm.levels.x>=0.0 && storm.overturn.w<=0.0 && storm.overturn.z<=1.0 {
        let flow=advect_billows(point,storm);
        let mass=textureSampleLevel(billows,periodic_filter,flow/(18400.0*path_scale(storm)),0.0);
        let variation=0.6*mass.r+0.4*mass.a-0.50;
        // Column lift already sets the saturated and clear parts
        // of a deck. Let overturning vary the transition without
        // moving a sample through either extinction threshold.
        let room=max(0.0,min(mixture.x-LIQUID_EDGE,LIQUID_CORE-mixture.x));
        mixture.x+=2.0*storm.overturn.y*room*variation;
    }
    if mixture.y>0.0 {
        // The large clumps travel with the upper air. Shear only
        // stretches the finer strands, which curl around those clumps.
        let air=point-vec3(storm.outflow.z,0.0,storm.outflow.w);
        let cell=storm.span.xyz/vec3<f32>(size);
        let width=length(cell*vec3(1.0,ICE_VERTICAL,1.0))*f32(textureDimensions(billows,0).x)/3.0;
        let lod=max(vec2(0.0),log2(width/vec2(23500.0,7200.0)));
        let tuft=textureSampleLevel(billows,periodic_filter,air/23500.0,lod.x);
        let swept=ice_axes(air+vec3(2100.0,480.0,2100.0)*(tuft.agb-0.5),storm.outflow.xy);
        let fibres=textureSampleLevel(billows,periodic_filter,swept/7200.0,lod.y);
        let broken=0.25*tuft.r+0.75*fibres.r;
        let clump=smoothstep(0.20,0.82,broken);
        mixture.y=clamp(mixture.y*(0.13+1.50*clump),0.0,1.0);
    }
    // Elsewhere the extra channel separates falling rain
    // from suspended water after filtering the lighting field.
    let rain=mixture.z*(1.0-max(mixture.x,0.68*mixture.y));
    let transport=select(rain,stream*mixture.x,storm.overturn.z>1.0);
    textureStore(coarse,id,vec4(mixture,transport));
}
