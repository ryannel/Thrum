@group(1) @binding(0) var depth:texture_depth_2d;
@group(2) @binding(0) var<uniform> cloud:CloudParams;
@group(2) @binding(4) var<uniform> light:ShowerLight;

// Sky radiance shares for the four fall speeds. The mean is one.
const FOCUS=vec4(0.5,2.25,0.25,1.0);
const_assert FOCUS.x+FOCUS.y+FOCUS.z+FOCUS.w==4.0;

struct Streak {
    @builtin(position) clip:vec4<f32>,
    @location(0) @interpolate(linear) local:vec2<f32>,
    @location(1) @interpolate(flat) source:vec4<f32>,
}
struct Output {
    @location(0) colour:vec4<f32>,
    @location(1) motion:vec4<f32>,
    @location(2) reactive:f32,
}

fn rain_hash(i:u32)->vec3<f32>{
    var n=vec3(i)*3u+vec3(1u,2u,3u);
    n=(n^(n>>vec3(16u)))*0x7feb352du;
    n=(n^(n>>vec3(15u)))*0x846ca68bu;
    return vec3<f32>(n^(n>>vec3(16u)))*(1.0/4294967296.0);
}

@vertex fn vertex(@builtin(vertex_index) v:u32,@builtin(instance_index) i:u32)->Streak {
    let empty=Streak(vec4(0.0,0.0,0.0,1.0),vec2(0.0),vec4(0.0));
    let field=cloud.weather[0];
    let air=cloud.weather[1];
    let family=i&3u;
    let offset=vec3(field.x,cloud.weather[2][family],field.y);
    let rel=air.z*(fract(rain_hash(i)+offset)-0.5);
    let r=length(rel);
    if r<=NEAR_FADE.x || r>=FAR_FADE.y {return empty;}
    let head=view.raster*vec4(view.camera.xyz+rel,1.0);
    let wind=vec3(air.x,-cloud.weather[3][family],air.y);
    let tail=head-view.raster*vec4(wind*air.w,0.0);
    if min(head.w,tail.w)<=0.15 {return empty;}
    let half_extent=0.5*vec2<f32>(cloud.render_extent);
    let delta=(tail.xy/tail.w-head.xy/head.w)*half_extent;
    let trail=length(delta);
    let axis=select(vec2(1.0,0.0),delta/max(0.001,trail),trail>0.001);
    let across=vec2(-axis.y,axis.x);
    let focal=half_extent.y*length(vec3(view.raster[0].y,view.raster[1].y,view.raster[2].y));
    let scale=focal/head.w;
    // The projected area per sample is constant in expectation at
    // every quality. Dilute it over the shutter length and pixel filter.
    let width=max(0.95,0.00115*scale);
    let smear=max(trail,2.0*width);
    let projected=field.w*scale*scale*(r/head.w);
    let fade=smoothstep(NEAR_FADE.x,NEAR_FADE.y,r)-smoothstep(FAR_FADE.x,FAR_FADE.y,r);
    let fill=clamp(field.z-f32(i),0.0,1.0);
    let peak=fade*fill*projected/(width*smear*0.84);
    if peak<0.001 {return empty;}
    let corner=array(vec2(0.0,-1.0),vec2(1.0,-1.0),vec2(0.0,1.0),
                     vec2(0.0,1.0),vec2(1.0,-1.0),vec2(1.0,1.0))[v];
    let point=mix(head,tail,corner.x);
    let pad=axis*((corner.x-0.5)*(smear-trail))+across*(corner.y*width);
    let clip=vec4(point.xy+pad*(point.w/half_extent),point.zw);
    let mu=clamp(dot(rel/r,cloud.physical.xyz),-1.0,1.0);
    let d=1.0+0.78*0.78-1.56*mu;
    let phase=0.07957747*(1.0-0.78*0.78)*inverseSqrt(d*d*d);
    // The same sky reaches each group of four representatives. Resolve
    // some of it in individual glints. Rotate their weights through the
    // fall speeds so no speed always catches the light. The drop keeps
    // its weight through camera motion, display jitter and a held tick.
    let share=FOCUS[(family+(i>>2u))&3u];
    let radiance=light.sky.rgb*share+light.beam.rgb*phase;
    return Streak(clip,corner,vec4(radiance,min(peak,0.85)));
}

@fragment fn fragment(p:Streak)->Output {
    if p.clip.z<textureLoad(depth,vec2<i32>(p.clip.xy),0) {discard;}
    let along=smoothstep(0.0,0.16,min(p.local.x,1.0-p.local.x));
    let opacity=p.source.a*along*(1.0-smoothstep(0.0,1.0,abs(p.local.y)));
    // Background velocity cannot reproject a passing drop. Keep its
    // core current and ease back to the surface history at the edges.
    let reaction=smoothstep(0.0,0.0625,opacity);
    return Output(vec4(p.source.rgb*opacity,1.0-opacity),vec4(0.0),reaction);
}
