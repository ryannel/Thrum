@group(1) @binding(0) var overlay_output: texture_storage_2d_array<rgba16float,write>;
@compute @workgroup_size(8,8)
fn weather_overlay(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=textureDimensions(overlay_output);
    if any(id.xy>=size) {return;}
    let direction=overlay_direction(id.z,(vec2<f32>(id.xy)+0.5)/vec2<f32>(size));
    let trace=weather_trace(atmosphere.camera_altitude.xyz,direction,storm.span.w,0.5,true);
    textureStore(overlay_output,id.xy,i32(id.z),vec4(trace.light,trace.transmission));
}
