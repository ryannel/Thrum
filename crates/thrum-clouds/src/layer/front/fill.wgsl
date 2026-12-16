@group(0) @binding(0) var<uniform> storm: FrontParams;
@group(0) @binding(1) var<storage, read> parcels: array<SourceParcel>;
@group(0) @binding(2) var<storage, read> bins: array<u32>;
@group(0) @binding(3) var coarse: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(4) var billows: texture_3d<f32>;
@group(0) @binding(5) var periodic_filter: sampler;

@compute @workgroup_size(8,4,4)
fn deposit(@builtin(global_invocation_id) id: vec3<u32>) {
    let size=textureDimensions(coarse);
    let grid=size/FRONT_TILE;
    let tile=id/FRONT_TILE;
    let i=tile.x + grid.x*(tile.y+grid.y*tile.z);
    let stop=bins[i+1u];
    let point=storm.minimum.xyz + (vec3<f32>(id)+0.5) * (storm.span.xyz / vec3<f32>(size));
    var mixture=vec3(0.0);
    for (var k=bins[i]; k<stop; k++) {
        let p=parcels[bins[k]];
        let centre=p.centre.xyz+p.drift.xyz*clamp(1.0-point.y*p.drift.w,0.0,1.0);
        let v=(point-centre)*p.inverse.xyz;
        let floor_fade=smoothstep(0.0,1.0,(point.y-p.centre.w)*p.inverse.w);
        mixture=max(mixture,p.composition.xyz*(floor_fade*max(0.0,1.0-dot(v,v))));
    }
    // Deform the bulk density once so that the cast shadow and interior
    // lighting see the same broad shapes as the view. Keep the floor and
    // support of every constituent. Air without condensate stays clear.
    if mixture.x>0.0 {
        let flow=advect_billows(point,storm);
        let mass=textureSampleLevel(billows,periodic_filter,flow/18400.0,0.0);
        let gust=textureSampleLevel(billows,periodic_filter,
            (flow+1150.0*(mass.agb-0.5))/8400.0,0.0);
        let curl=0.56*mass.r+0.44*gust.a;
        let support=smoothstep(0.0,0.23,mixture.x);
        mixture.x=clamp(mixture.x+support*(curl-0.50)*0.82,0.0,1.0);
    }
    if mixture.y>0.0 {
        let swept=ice_coordinates(point,storm);
        let tuft=textureSampleLevel(billows,periodic_filter,swept/13300.0,0.0);
        let fibres=textureSampleLevel(billows,periodic_filter,(swept+480.0*(tuft.agb-0.5))/6100.0,0.0);
        let broken=0.63*tuft.r+0.37*fibres.r;
        mixture.y=clamp(mixture.y+0.74*smoothstep(0.0,0.26,mixture.y)*(broken-0.55),0.0,1.0);
    }
    textureStore(coarse,id,vec4(mixture,0.0));
}
