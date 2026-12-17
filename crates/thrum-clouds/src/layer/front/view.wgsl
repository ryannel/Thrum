@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(6) var output_light: texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(7) var output_front: texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(11) var<storage,read_write> shower:ShowerLight;

fn illuminate_shower(camera:vec3<f32>)->ShowerLight{
    if cloud.weather[0].z<=0.0 {return ShowerLight(vec4(0.0),vec4(0.0));}
    let field=sample_bank(frontal_position(camera,storm));
    // Undo the stored path compression for the direct solar beam.
    let sun=pow(clamp(field.g/max(1e-6,field.r),0.0,1.0),1.0/BEAM_RATE);
    let scale=environment_storage_scale();
    let sky=environment_diffuse(vec3(0.0,1.0,0.0))*(0.31830989*scale);
    let beam=sun_irradiance(camera)*(scale*sun);
    return ShowerLight(vec4(sky,0.0),vec4(beam,0.0));
}

@compute @workgroup_size(8,8)
fn weather_view(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy>=cloud.active_extent) {return;}
    let uv=(vec2<f32>(id.xy)+0.5)/vec2<f32>(cloud.active_extent);
    let screen=uv*vec2(2.0,-2.0)+vec2(-1.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;
    if all(id.xy==vec2(0u)) {shower=illuminate_shower(camera);}
    let clip=cloud.inverse_raster*vec4(screen,0.0,1.0);
    let direction=normalize(clip.xyz/clip.w-camera);
    let depth=textureLoad(scene_depth,vec2<i32>(uv*vec2<f32>(cloud.render_extent)),0);
    var end=storm.span.w;
    if depth>0.0 {
        let surface=cloud.inverse_raster*vec4(screen,depth,1.0);
        end=distance(surface.xyz/surface.w,camera);
    }
    // Adjacent rays cover both half-interval midpoints. Keep the
    // pattern fixed through pauses, camera cuts and weather seeks.
    let even=((id.x^id.y)&1u)==0u;
    let offset=select(0.25,0.75,even);
    let trace=weather_trace(camera,direction,end,offset,false);
    let opacity=1.0-trace.transmission;
    var light=trace.light;
    if opacity>0.0 {
        let under=select(0.0,saturate(1.0-trace.ice/opacity),storm.overturn.w>0.0);
        let air=environment_aerial_to_cloud(camera+direction*trace.distance,uv,under);
        light=light*air.transmission+air.scatter*opacity;
    }
    textureStore(output_light,id.xy,0,vec4(light*environment_storage_scale(),trace.transmission));
    // Opacity-weighted position and separate shares of both layers stay
    // meaningful after linear filtering across neighbouring clear rays.
    let marker=select(0.0,1.0,depth>0.0);
    textureStore(output_front,id.xy,0,vec4(trace.distance*0.001*opacity,trace.ice,trace.thermal,marker));
}
