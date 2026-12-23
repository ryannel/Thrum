// Build one level of the sky's mip chain. The first step copies reflection
// level zero and each later step averages the four texels above it.
@group(0) @binding(0) var chain_input: texture_2d_array<f32>;
@group(0) @binding(1) var chain_output: texture_storage_2d_array<rgba16float,write>;
@compute @workgroup_size(REFLECTION_CHAIN_EDGE,REFLECTION_CHAIN_EDGE)
fn chain_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size=textureDimensions(chain_output);
    if any(id.xy>=size) { return; }
    let face=i32(id.z);
    let first=vec2<i32>(id.xy);
    var value: vec4<f32>;
    if textureDimensions(chain_input).x==size.x {
        value=textureLoad(chain_input,first,face,0);
        if all(id==vec3(0u)) { keep_sky_encoding(); }
    } else {
        let corner=2*first;
        value=0.25*(textureLoad(chain_input,corner,face,0)
            +textureLoad(chain_input,corner+vec2(1,0),face,0)
            +textureLoad(chain_input,corner+vec2(0,1),face,0)
            +textureLoad(chain_input,corner+vec2(1,1),face,0));
    }
    textureStore(chain_output,first,face,value);
}
