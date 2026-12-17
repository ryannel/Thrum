@group(0) @binding(0) var<uniform> storm: FrontParams;
@group(0) @binding(1) var<storage, read> parcels: array<SourceParcel>;
@group(0) @binding(2) var<storage, read> bins: array<u32>;
@group(0) @binding(3) var coarse: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(4) var billows: texture_3d<f32>;
@group(0) @binding(5) var periodic_filter: sampler;

@group(0) @binding(6) var air_mass: texture_storage_3d<rgba8unorm, write>;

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
        let delta=raw.xz-AIR_WIDTH*round(raw.xz/AIR_WIDTH);
        let v=vec3(delta.x,raw.y,delta.y)*p.inverse.xyz;
        let base=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
        amount=max(amount,p.composition.x*base*max(0.0,1.0-dot(v,v)));
    }
    if amount>0.0 {
        // Both horizontal erosion wavelengths divide the period exactly.
        let flow=point-vec3(0.0,storm.lift.z,0.0);
        let head=textureSampleLevel(billows,periodic_filter,flow*(3.0/AIR_WIDTH),0.0);
        let tuft=textureSampleLevel(billows,periodic_filter,(flow+690.0*(head.agb-0.5))*(6.0/AIR_WIDTH),0.0);
        let curl=0.52*head.r+0.48*tuft.a;
        amount=clamp(amount+smoothstep(0.0,0.21,amount)*(curl-0.50)*0.82,0.0,1.0);
    }
    textureStore(air_mass,id,vec4(amount,0.0,0.0,0.0));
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
    let point=storm.minimum.xyz + (vec3<f32>(id)+0.5) * (storm.span.xyz / vec3<f32>(size));
    var mixture=vec3(0.0);
    for (var k=bins[i]; k<stop; k++) {
        let entry=bins[k];
        let base=(entry>>FRONT_GROUP)*FRONT_GROUP;
        var bits=entry&((1u<<FRONT_GROUP)-1u);
        while bits!=0u {
            let p=parcels[base+firstTrailingBit(bits)];
            bits&=bits-1u;
            let centre=p.centre.xyz+p.drift.xyz*clamp(p.composition.w-point.y*p.drift.w,0.0,1.0);
            let v=(point-centre)*p.inverse.xyz;
            let floor_fade=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
            var local=p.composition.xyz*(floor_fade*max(0.0,1.0-dot(v,v)));
            if local.x>0.0 {
                // Carry the smaller lobes up, over and back with their own
                // parcel. Keep the coordinate along the line continuous.
                let offset=vec3(point.x,point.yz-centre.yz);
                let gust=textureSampleLevel(billows,periodic_filter,offset/8400.0,0.0);
                local.x=clamp(local.x+0.44*0.82*smoothstep(0.0,0.23,local.x)*(gust.a-0.50),0.0,1.0);
            }
            mixture=max(mixture,local);
        }
    }
    // Deform the bulk density once so that the cast shadow and interior
    // lighting see the same broad shapes as the view. Keep the floor and
    // support of every constituent. Air without condensate stays clear.
    if mixture.x>0.0 {
        let flow=advect_billows(point,storm);
        let mass=textureSampleLevel(billows,periodic_filter,flow/18400.0,0.0);
        let support=smoothstep(0.0,0.23,mixture.x);
        mixture.x=clamp(mixture.x+0.56*0.82*support*(mass.r-0.50),0.0,1.0);
    }
    if mixture.y>0.0 {
        let swept=ice_coordinates(point,storm);
        let cell=storm.span.xyz/vec3<f32>(size);
        let width=length(cell*vec3(1.0,1.65,1.0))*f32(textureDimensions(billows,0).x)/3.0;
        let lod=max(vec2(0.0),log2(width/vec2(13300.0,6100.0)));
        let tuft=textureSampleLevel(billows,periodic_filter,swept/13300.0,lod.x);
        let fibres=textureSampleLevel(billows,periodic_filter,(swept+480.0*(tuft.agb-0.5))/6100.0,lod.y);
        let broken=0.63*tuft.r+0.37*fibres.r;
        mixture.y=clamp(mixture.y*(1.0+1.45*(broken-0.52)),0.0,1.0);
    }
    // Reserve room for the lower light path in the lighting volume.
    // Interpolate the rain fraction after accounting for occupied water.
    let rain=mixture.z*(1.0-max(mixture.x,0.68*mixture.y));
    textureStore(coarse,id,vec4(mixture,rain));
}
