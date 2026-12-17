struct GpuSunMapping {
    region: vec4<f32>,
    plane_drift: vec4<f32>,
    path_border: vec4<f32>,
    far: vec4<f32>,
    near: vec4<f32>,
    middle: vec4<f32>,
};

fn cloud_path_supported() -> bool {
    return cloud_field.plane_drift.w != 0.0;
}

fn atlas_tau(point:vec2<f32>,region:vec4<f32>,tile:vec2<f32>)->f32 {
    let size=vec2<f32>(textureDimensions(cloud_optical_depth));
    let uv=clamp((point-region.xy)/region.z,1.0/size,vec2<f32>(1.0)-1.0/size);
    return max(0.0,textureSampleLevel(cloud_optical_depth,aerial_sampler,(tile+uv)*0.5,0.0).r);
}
fn atlas_weight(point:vec2<f32>,region:vec4<f32>)->f32 {
    let edge=min(point-region.xy,region.xy+region.z-point);
    return smoothstep(0.0,region.z*0.15,min(edge.x,edge.y));
}

fn cloud_plane_factor(world_point:vec3<f32>)->f32 {
    let profile=cloud_field.far.z!=0.0;
    let ceiling=select(cloud_field.plane_drift.x,cloud_field.near.w,profile);
    if !cloud_path_supported() || world_point.y>=ceiling {return 1.0;}
    let direction=cloud_field.path_border.xyz;
    let rise=world_point.y-cloud_field.plane_drift.x;
    if cloud_field.far.z==2.0 {
        let span=cloud_field.region.z-cloud_field.region.x;
        let xz=world_point.xz-0.5*(cloud_field.region.zw+cloud_field.region.xy);
        let sun=vec3(direction.x,cloud_field.middle.x,direction.z);
        let focus=cloud_field.plane_drift.x-cloud_field.near.x;
        let section=cloud_section(sun,span,ceiling-cloud_field.plane_drift.x,cloud_field.far.w,focus);
        let ray=cloud_project(section,vec3(xz.x,rise,xz.y));
        let uv=cloud_uv(section,saturate(ray.xy));
        let moments=textureSampleLevel(cloud_optical_depth,aerial_sampler,uv,0.0);
        let border=max(0.001,cloud_field.path_border.w);
        var margin=vec2(border/span);
        var tau=0.0;
        if focus>0.0 {
            tau=cloud_remaining(moments.rgb,ray.z);
            // Project the border as well as the ray. A fixed fraction
            // of a tall section would fade a low Sun at the eye.
            margin.y=(border*abs(sun.y)+80.0*section.slope.x)/section.span;
            let ice=cloud_field.near.yz;
            let above=saturate((ice.y-world_point.y)/max(1.0,ice.y-ice.x));
            tau+=moments.a*above;
        } else {
            tau=cloud_layer(moments,ray.z);
        }
        let edge=min(ray.xy,1.0-ray.xy)/margin;
        let weight=smoothstep(0.0,1.0,min(edge.x,edge.y));
        return mix(exp(-max(0.0,cloud_field.far.x)),exp(-tau),weight);
    }
    var distance=0.0;
    let bend=cloud_field.far.w;
    if profile && bend>0.0 {
        // The sunward crossing has positive slope even for a
        // Sun below the tangent. Receivers below it use the datum.
        if rise>0.0 {
            let slope=abs(direction.y);
            distance=-2.0*rise/(slope+sqrt(slope*slope+4.0*bend*rise));
        }
    } else {
        distance=-rise/direction.y;
    }
    let point=world_point.xz+direction.xz*distance-cloud_field.plane_drift.yz;
    let uv=(point-cloud_field.region.xy)/(cloud_field.region.zw-cloud_field.region.xy);
    let edge=min(point-cloud_field.region.xy,cloud_field.region.zw-point);
    let width=max(0.001,cloud_field.path_border.w);
    let w=smoothstep(0.0,width,min(edge.x,edge.y));
    var tau=0.0;
    if cloud_field.far.y==1.0 {
        let outer=vec4<f32>(cloud_field.region.xy,cloud_field.region.z-cloud_field.region.x,0.0);
        tau=atlas_tau(point,outer,vec2<f32>(0.0,1.0));
        tau=mix(tau,atlas_tau(point,cloud_field.middle,vec2<f32>(1.0,0.0)),atlas_weight(point,cloud_field.middle));
        tau=mix(tau,atlas_tau(point,cloud_field.near,vec2<f32>(0.0)),atlas_weight(point,cloud_field.near));
    }else{
        let depths=textureSampleLevel(cloud_optical_depth,aerial_sampler,saturate(uv),0.0);
        tau=max(0.0,depths.r);
        if profile {
            // Difference cumulative depths on the same ray. Count the
            // fraction of each interval that lies above this receiver.
            let lo=vec4(cloud_field.plane_drift.x,cloud_field.near.xyz);
            let above=saturate((cloud_field.near-world_point.y)/max(vec4(1e-5),cloud_field.near-lo));
            tau=max(0.0,dot(depths-vec4(depths.yzw,0.0),above));
        }
    }
    return mix(exp(-max(0.0,cloud_field.far.x)),exp(-tau),w);
}
