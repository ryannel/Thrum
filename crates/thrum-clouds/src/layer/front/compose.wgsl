// The front has one integrated ray per texel. Use the hardware filter
// for a continuous patch of sky. At a silhouette, rays stopped by
// foreground geometry cannot contribute to an unobstructed background.
@group(1) @binding(0) var depth:texture_depth_2d;
@group(2) @binding(0) var<uniform> cloud:CloudParams;
@group(2) @binding(1) var transport:texture_2d_array<f32>;
@group(2) @binding(2) var front:texture_2d_array<f32>;
@group(2) @binding(3) var linear_filter:sampler;

@vertex fn vertex(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32> {
    let vertices=array<vec2<f32>,3>(vec2(-1.0,-1.0),vec2(3.0,-1.0),vec2(-1.0,3.0));
    return vec4(vertices[i],0.0,1.0);
}

struct Output {
    @location(0) colour:vec4<f32>,
    @location(1) motion:vec4<f32>,
    @location(2) reactive:f32,
}
struct Transport {
    light:vec4<f32>,
    weights:vec4<f32>,
}

@fragment fn fragment(@builtin(position) position:vec4<f32>)->Output {
    let uv=position.xy/aux.extent.xy;
    let extent=vec2<f32>(cloud.active_extent);
    let at=clamp(uv*extent,vec2(0.5),extent-0.5);
    let stop=textureLoad(depth,vec2<i32>(position.xy),0);
    var layer:Transport;
    if stop==0.0 {
        // The active image can be smaller than its allocation.
        // Taps one ray apart give the two integration phases equal
        // weight in the interior, even at a fractional render scale.
        // Match the filter for light, opacity, depth and motion.
        let unit=1.0/vec2<f32>(textureDimensions(front,0));
        let a=vec2(max(0.5,at.x-0.5),at.y)*unit;
        let b=vec2(min(extent.x-0.5,at.x+0.5),at.y)*unit;
        layer.weights=0.5*(textureSampleLevel(front,linear_filter,a,0,0.0)
                          +textureSampleLevel(front,linear_filter,b,0,0.0));
        if layer.weights.w>0.0 {
            // The nearest sample includes every opening in its block.
            // Another block can point below the horizon. Keep the sky
            // transport at this edge with the pixels that admitted it.
            let pixel=vec2<u32>(position.xy);
            let owner=vec2<i32>(((2u*pixel+1u)*cloud.active_extent)/(2u*cloud.render_extent));
            layer.weights=textureLoad(front,owner,0,0);
            layer.light=textureLoad(transport,owner,0,0);
        } else {
            layer.light=0.5*(textureSampleLevel(transport,linear_filter,a,0,0.0)
                            +textureSampleLevel(transport,linear_filter,b,0,0.0));
        }
    } else {
        layer.weights=textureLoad(front,vec2<i32>(at),0,0);
        layer.light=textureLoad(transport,vec2<i32>(at),0,0);
    }
    let opacity=1.0-layer.light.a;
    if opacity<=0.0 {discard;}
    let far=cloud.inverse_raster*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
    let ray=normalize(far.xyz/far.w-view.camera.xyz);
    let point=view.camera.xyz+ray*(1000.0*layer.weights.x/opacity);
    if stop>0.0 {
        let raster=view.raster*vec4(point,1.0);
        if stop>raster.z/raster.w {discard;}
    }
    var motion=vec2(65504.0);
    if cloud.temporal.x!=0u {
        // The storm runs ahead of the surrounding air. Each occupied
        // part of the ray votes by its share of removed light.
        let air=clamp(layer.weights.z/opacity,0.0,1.0);
        let ice=clamp(layer.weights.y/opacity,0.0,1.0-air);
        let drift=cloud.drift.zw*(1.0-air-ice)+cloud.drift.xy*air+cloud.heights.xy*ice;
        let previous=view.previous*vec4(point-vec3(drift.x,0.0,drift.y),1.0);
        let current=view.unjittered*vec4(point,1.0);
        if previous.w>0.0 && current.w>0.0 {
            motion=(previous.xy/previous.w-current.xy/current.w)*vec2(0.5,-0.5)*aux.extent.xy;
        }
    }
    return Output(layer.light,vec4(motion,0.0,select(0.0,1.0,opacity>0.5)),opacity*0.19);
}
