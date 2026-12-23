// Filtered importance sampling of the sky's mip chain. The prepared samples
// weigh the same, and each carries the chain level that covers its share.
@group(0) @binding(0) var reflection_chain: texture_cube<f32>;
@group(0) @binding(1) var chain_sampler: sampler;
@group(0) @binding(2) var reflection_output: texture_storage_2d_array<rgba16float,write>;
@group(0) @binding(3) var<storage,read> prefilter_samples: array<vec4<f32>>;
// A texel's taps are shared by this level's lanes, so the few texels of a rough
// level still fill the workgroup instead of summing their taps one by one.
var<workgroup> radiances: array<vec4<f32>,REFLECTION_CHAIN_GROUP>;
@compute @workgroup_size(REFLECTION_CHAIN_GROUP)
fn filter_main(
    @builtin(local_invocation_index) index: u32,
    @builtin(workgroup_id) group: vec3<u32>,
) {
    let size=textureDimensions(reflection_output);
    let mip=countLeadingZeros(size.x)-countLeadingZeros(REFLECTION_SIZE);
    let lanes=CHAIN_LANES[mip];
    let texels=REFLECTION_CHAIN_GROUP/lanes;
    let texel=group.x*texels+index/lanes;
    let id=vec3(texel%size.x,texel/size.x,group.y);
    let normal=cube_direction(id.z,(vec2<f32>(id.xy)+0.5)/vec2<f32>(size));
    var up=vec3(0.0,0.0,1.0);
    if abs(normal.z)>0.999 { up=vec3(1.0,0.0,0.0); }
    let tangent=normalize(cross(up,normal));
    let bitangent=cross(normal,tangent);
    let span=CHAIN_SPANS[mip];
    var radiance=vec4(0.0);
    for(var sample=index%lanes;sample<span.y;sample+=lanes) {
        let prepared=prefilter_samples[span.x+sample];
        let direction=tangent*prepared.x+bitangent*prepared.y+normal*prepared.z;
        // A cube texel covers less of the sphere toward the face corners.
        let axis=max(abs(direction.x),max(abs(direction.y),abs(direction.z)));
        let level=max(0.0,prepared.w-1.5*log2(axis));
        radiance+=textureSampleLevel(reflection_chain,chain_sampler,direction,level);
    }
    radiances[index]=radiance;
    workgroupBarrier();
    if index%lanes!=0u { return; }
    if all(id==vec3(0u)) { publish_chain_encoding(mip); }
    radiance=vec4(0.0);
    for(var lane=0u;lane<lanes;lane++) { radiance+=radiances[index+lane]; }
    textureStore(reflection_output,vec2<i32>(id.xy),i32(id.z),radiance/f32(span.y));
}
