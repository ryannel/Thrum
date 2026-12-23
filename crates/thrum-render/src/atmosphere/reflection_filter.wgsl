// Filtered importance sampling of the sky's mip chain. The prepared samples
// weigh the same, and each carries the chain level that covers its share.
@group(0) @binding(0) var reflection_chain: texture_cube<f32>;
@group(0) @binding(1) var chain_sampler: sampler;
@group(0) @binding(2) var reflection_output: texture_storage_2d_array<rgba16float,write>;
@group(0) @binding(3) var<storage,read> prefilter_samples: array<vec4<f32>>;
@compute @workgroup_size(REFLECTION_CHAIN_EDGE,REFLECTION_CHAIN_EDGE)
fn filter_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size=textureDimensions(reflection_output);
    if any(id.xy>=size) { return; }
    let mip=countLeadingZeros(size.x)-countLeadingZeros(REFLECTION_SIZE);
    if all(id==vec3(0u)) { publish_chain_encoding(mip); }
    let normal=cube_direction(id.z,(vec2<f32>(id.xy)+0.5)/vec2<f32>(size));
    var up=vec3(0.0,0.0,1.0);
    if abs(normal.z)>0.999 { up=vec3(1.0,0.0,0.0); }
    let tangent=normalize(cross(up,normal));
    let bitangent=cross(normal,tangent);
    let span=CHAIN_SPANS[mip];
    var radiance=vec4(0.0);
    for(var sample=0u;sample<span.y;sample++) {
        let prepared=prefilter_samples[span.x+sample];
        let direction=tangent*prepared.x+bitangent*prepared.y+normal*prepared.z;
        // A cube texel covers less of the sphere toward the face corners.
        let axis=max(abs(direction.x),max(abs(direction.y),abs(direction.z)));
        let level=max(0.0,prepared.w-1.5*log2(axis));
        radiance+=textureSampleLevel(reflection_chain,chain_sampler,direction,level);
    }
    textureStore(reflection_output,vec2<i32>(id.xy),i32(id.z),radiance/f32(span.y));
}
