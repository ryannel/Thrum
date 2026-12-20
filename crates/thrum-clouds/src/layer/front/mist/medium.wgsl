@group(1) @binding(10) var<uniform> cloud_ambient: array<vec4<f32>,35>;
@group(1) @binding(13) var noise_sampler: sampler;
const PI: f32 = 3.141592653589793;

fn cloud_smooth(t:f32)->f32 {return ground_cubic(t);}
fn ground_incidence()->f32 {return max(0.0001,cloud_field.path_border.y);}
fn cloud_window_depths(world:vec3<f32>, start:f32, limits:vec2<f32>)->vec3<f32>{
    let depth = -log(max(1e-30,cloud_plane_factor(world)));
    return vec3(depth);
}

// Evaluate a deterministic mean across the depth interval. A single
// jittered point can make a whole cell appear and disappear as it
// touches a moving plume. Use the same weights for every coefficient.
@compute @workgroup_size(8,8,1)
fn integrate(@builtin(global_invocation_id) cell:vec3<u32>){
    if any(cell.xy >= textureDimensions(medium_out)) { return; }
    let xy = vec2<i32>(cell.xy);
    let layer = i32(cell.z);
    if detail.x == 0u {
        textureStore(medium_out,xy,layer,vec4(0.0));
        return;
    }
    let eye = medium_observer.camera_altitude.xyz;
    let sample = medium_sample_point(cell);
    let ray = normalize(sample.xyz - eye);
    let a = volume_distance(cell.z);
    let b = volume_distance(cell.z+1u);
    let y = eye.y + ray.y * vec2(a,b);
    let range = ground_frame.ground_heights.xy;
    var total = vec4(0.0);
    let plane=ground_light_window.top_border.zw;
    let virtual_eye=vec3(eye.x,2.0*plane.x-eye.y,eye.z);
    if max(y.x,y.y) >= range.x && min(y.x,y.y) < range.y {
        let sun = medium_observer.sun_lux.xyz;
        let sky = ground_sky_limit(ray,sun);
        let count = min(detail.z,max(1u,u32(ceil((b-a)*1.5))));
        let ds = (b-a)/f32(count);
        for (var i=0u; i<count; i++){
            let distance = a+(f32(i)+0.5)*ds;
            let at = eye+ray*distance;
            if at.y < range.x || at.y >= range.y {continue;}
            let pair = ground_pair(at,ray,sun,distance,1.0,false,sky,vec4(virtual_eye,plane.y));
            let mist = pair.main;
            let beam = ground_solar_kernel(mist,cloud_ambient[34].rgb,sky);
            let ambient = dot(mist.ambient,vec3(0.2126,0.7152,0.0722));
            // The virtual observer has the same bearing but a different
            // elevation. A narrow forward lobe can move off the Sun
            // entirely. Keep the angular response for each substep.
            var back = mist;
            back.solar_kernel = pair.reflected;
            // The view volume applies the combined band and scene
            // visibility to both kernels, exactly once.
            let reflected = ground_solar_kernel(back,cloud_ambient[34].rgb,sky);
            total += ground_near_weight(distance) * vec4(mist.extinction,beam,ambient,reflected);
        }
        total /= f32(count);
    }
    textureStore(medium_out,xy,layer,total);
}
