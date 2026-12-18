@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(6) var output_light: texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(7) var output_front: texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(11) var<storage,read_write> shower:ShowerLight;

fn illuminate_shower(camera:vec3<f32>)->ShowerLight{
    if cloud.weather[0].z<=0.0 {return ShowerLight(vec4(0.0),vec4(0.0));}
    let eye=frontal_position(camera,storm);
    let field=sample_bank(eye);
    let resolve=resolve_sun(storm);
    var path=unpack_beam(clamp(field.g/max(1e-6,field.r),0.0,1.0),resolve);
    if resolve && path>0.0 {
        let here=sun_sigma(eye,vec2(0.0),true);
        path=local_beam(path,eye,here,vec2(0.0),true);
    }
    let sun=pow(path,1.0/BEAM_RATE);
    let scale=environment_storage_scale();
    let sky=environment_diffuse(vec3(0.0,1.0,0.0))*(0.31830989*scale);
    let beam=sun_irradiance(camera)*(scale*sun);
    return ShowerLight(vec4(sky,0.0),vec4(beam,0.0));
}

// Integrate a sky ray if a piece of sky falls in the sample's
// footprint. In a mixed block, aim through the exposed pixel centres.
// The centre of the block itself can point below the horizon.
fn view_sample(id: vec2<u32>, uv: vec2<f32>) -> vec3<f32> {
    let source = cloud.render_extent;
    let size = cloud.active_extent;
    let full = vec2<f32>(source);
    let at = vec2<i32>(uv * full);
    if all(2u * size == source) {
        let start = vec2<i32>(id * 2u);
        let a = textureLoad(scene_depth, start, 0);
        let b = textureLoad(scene_depth, start + vec2(0, 1), 0);
        let c = textureLoad(scene_depth, start + vec2(1, 0), 0);
        let d = textureLoad(scene_depth, start + vec2(1), 0);
        if max(max(a, b), max(c, d)) == 0.0 { return vec3(uv, 0.0); }
        if min(min(a, b), min(c, d)) > 0.0 {
            let right = at > start;
            let centre = select(select(a, c, right.x), select(b, d, right.x), right.y);
            return vec3(uv, centre);
        }
        let sky = select(vec4(0.0), vec4(1.0), vec4(a,b,c,d) == vec4(0.0));
        let offset = vec2(sky.z+sky.w, sky.y+sky.w) / dot(sky, vec4(1.0));
        return vec3((vec2<f32>(start) + 0.5 + offset) / full, 0.0);
    }
    let depth = textureLoad(scene_depth, at, 0);
    if depth == 0.0 { return vec3(uv, depth); }
    // ceil(edge * source / size - 0.5). Integer bounds avoid ties at
    // pixel centres. Even 30% has at most four pixels along each axis.
    let first = (2u * id * source + size - 1u) / (2u * size);
    let limit = (2u * (id + 1u) * source + size - 1u) / (2u * size);
    var sky = vec3(0.0);
    for (var y = first.y; y < limit.y; y++) {
        for (var x = first.x; x < limit.x; x++) {
            if textureLoad(scene_depth, vec2<i32>(vec2(x, y)), 0) == 0.0 {
                sky += vec3(vec2<f32>(vec2(x, y)), 1.0);
            }
        }
    }
    if sky.z > 0.0 { return vec3((sky.xy / sky.z + 0.5) / full, 0.0); }
    return vec3(uv, depth);
}

@compute @workgroup_size(8,8)
fn weather_view(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy>=cloud.active_extent) {return;}
    let sample=view_sample(id.xy,(vec2<f32>(id.xy)+0.5)/vec2<f32>(cloud.active_extent));
    let uv=sample.xy;
    let screen=uv*vec2(2.0,-2.0)+vec2(-1.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;
    if all(id.xy==vec2(0u)) {shower=illuminate_shower(camera);}
    let clip=cloud.inverse_raster*vec4(screen,0.0,1.0);
    let direction=normalize(clip.xyz/clip.w-camera);
    let depth=sample.z;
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
