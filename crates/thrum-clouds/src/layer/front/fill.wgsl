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
    let tile=id/FRONT_TILE;
    let grid=size/FRONT_TILE;
    let i=BANK_TILES+tile.x+grid.x*(tile.y+grid.y*tile.z);
    let stop=bins[i+1u];
    let point=air_point((vec3<f32>(id)+0.5)/vec3<f32>(size),storm);
    var amount=0.0;
    for (var k=bins[i]; k<stop; k++){
        let p=parcels[bins[k]];
        let raw=point-p.centre.xyz;
        let delta=raw.xz-storm.overturn.x*round(raw.xz/storm.overturn.x);
        let v=vec3(delta.x,raw.y,delta.y)*p.inverse.xyz;
        let base=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
        amount=max(amount,p.composition.x*base*max(0.0,1.0-dot(v,v)));
    }
    if amount>0.0 {
        // Both horizontal erosion wavelengths divide the period exactly.
        let flow=point-vec3(0.0,storm.lift.z,0.0);
        let head=textureSampleLevel(billows,periodic_filter,flow*(3.0/storm.overturn.x),0.0);
        let tuft=textureSampleLevel(billows,periodic_filter,(flow+690.0*(storm.overturn.x/AIR_WIDTH)*(head.agb-0.5))*(6.0/storm.overturn.x),0.0);
        let curl=0.52*head.r+0.48*tuft.a;
        amount=clamp(amount+smoothstep(0.0,0.21,amount)*(curl-0.50)*0.82,0.0,1.0);
    }
    textureStore(air_mass,id,vec4(amount,0.0,0.0,0.0));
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
    if storm.deck.w>0.0 {
        let slot=id.x+size.x*id.z;
        mixture=lifted(columns[slot],point.y);
        if storm.overturn.z>1.0 {
            mixture=max(mixture,lifted(columns[slot+size.x*size.z],point.y));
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
            var local=p.composition.xyz*(floor_fade*max(0.0,1.0-dot(v,v)));
            if local.x>0.0 {
                // Carry the smaller lobes up, over and back with their own
                // parcel. Keep the coordinate along the line continuous.
                let offset=vec3(point.x,point.yz-centre.yz);
                let gust=textureSampleLevel(billows,periodic_filter,offset/8400.0,0.0);
                local.x=clamp(local.x+0.32*smoothstep(0.0,0.25,local.x)*(gust.a-0.50),0.0,1.0);
            }
            mixture=max(mixture,local);
        }
    }
    // Deform the bulk density once so that the cast shadow and interior
    // lighting see the same broad shapes as the view. Keep the floor and
    // support of every constituent. Air without condensate stays clear.
    if mixture.x>0.0 {
        let flow=advect_billows(point,storm);
        let mass=textureSampleLevel(billows,periodic_filter,flow/(18400.0*path_scale(storm)),0.0);
        let variation=0.6*mass.r+0.4*mass.a-0.50;
        if storm.deck.w>0.0 {
            // Column lift already sets the saturated and clear parts
            // of a deck. Let overturning vary the transition without
            // moving a sample through either extinction threshold.
            let room=max(0.0,min(mixture.x-LIQUID_EDGE,LIQUID_CORE-mixture.x));
            mixture.x+=2.0*storm.overturn.y*room*variation;
        } else {
            let support=smoothstep(0.0,0.30,mixture.x);
            mixture.x=clamp(mixture.x+0.84*storm.overturn.y*support*variation,0.0,1.0);
        }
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
    // Reserve room for the lower light path in the lighting volume.
    // Interpolate the rain fraction after accounting for occupied water.
    let rain=mixture.z*(1.0-max(mixture.x,0.68*mixture.y));
    textureStore(coarse,id,vec4(mixture,rain));
}
