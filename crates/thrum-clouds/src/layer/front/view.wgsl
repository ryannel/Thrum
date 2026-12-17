@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(6) var output_light: texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(7) var output_front: texture_storage_2d_array<rgba16float,write>;
@compute @workgroup_size(8,8)
fn weather_view(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy>=cloud.active_extent) {return;}
    let uv=(vec2<f32>(id.xy)+0.5)/vec2<f32>(cloud.active_extent);
    let screen=uv*vec2(2.0,-2.0)+vec2(-1.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;
    let clip=cloud.inverse_raster*vec4(screen,0.0,1.0);
    let direction=normalize(clip.xyz/clip.w-camera);
    let depth=textureLoad(scene_depth,vec2<i32>(uv*vec2<f32>(cloud.render_extent)),0);
    var end=storm.span.w;
    if depth>0.0 {
        let surface=cloud.inverse_raster*vec4(screen,depth,1.0);
        end=distance(surface.xyz/surface.w,camera);
    }
    let trace=weather_trace(camera,direction,end,false);
    let opacity=1.0-trace.transmission;
    var light=trace.light;
    if opacity>0.0 {
        let air=environment_aerial(camera+direction*trace.distance,uv);
        light=light*air.transmission+air.scatter*opacity;
    }
    textureStore(output_light,id.xy,0,vec4(light*environment_storage_scale(),trace.transmission));
    // Opacity-weighted position and separate shares of both layers stay
    // meaningful after linear filtering across neighbouring clear rays.
    let marker=select(0.0,1.0,depth>0.0);
    textureStore(output_front,id.xy,0,vec4(trace.distance*0.001*opacity,trace.ice,trace.thermal,marker));
}
